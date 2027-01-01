import AppKit
import Foundation

/// A version shown to the user and the package revision used for in-place updates.
struct SuiteVersion: Equatable, Comparable {
  let version: String
  let build: String

  static func valid(_ value: String) -> Bool {
    value.utf8.count <= 40
      && value.range(
        of: #"\A[0-9]{1,9}(\.[0-9]{1,9}){0,3}\z"#, options: .regularExpression) != nil
  }

  init(_ version: String, _ build: String) throws {
    guard Self.valid(version), Self.valid(build) else {
      throw SetupError("An app version is missing or unreadable.")
    }
    self.version = version
    self.build = build
  }

  static func < (lhs: Self, rhs: Self) -> Bool {
    let order = lhs.version.compare(rhs.version, options: .numeric)
    return order == .orderedAscending
      || (order == .orderedSame
        && lhs.build.compare(rhs.build, options: .numeric) == .orderedAscending)
  }

  func label(comparedTo other: SuiteVersion?) -> String {
    other?.version == version ? "\(version) (build \(build))" : version
  }
}

struct SuiteInstaller: Equatable {
  let url: URL
  let package: Package
  let version: SuiteVersion
  let hubVersion: SuiteVersion
  let minimum: String
  let executableHash: String
  var product: Product { package.primary.product }
  var resources: URL { url.appendingPathComponent("Contents/Resources") }

  static func supported(_ minimum: String) -> Bool {
    guard SuiteVersion.valid(minimum) else { return false }
    let parts = minimum.split(separator: ".").compactMap { Int($0) }
    guard (1...3).contains(parts.count) else { return false }
    let numbers = parts + [0, 0]
    return ProcessInfo.processInfo.isOperatingSystemAtLeast(
      .init(majorVersion: numbers[0], minorVersion: numbers[1], patchVersion: numbers[2]))
  }

  static func read(_ product: Product, from folder: URL) throws -> Self? {
    let url = folder.appendingPathComponent("Install " + product.file)
    guard try SetupFiles.present(url) else { return nil }
    let contents = url.appendingPathComponent("Contents")
    let resources = contents.appendingPathComponent("Resources")
    let binary = contents.appendingPathComponent("MacOS/neural-setup")
    let invalid = SetupError("Choose a complete, compatible installer for \(product.name).")
    #if arch(arm64)
      let architecture = CPU_TYPE_ARM64
    #else
      let architecture = CPU_TYPE_X86_64
    #endif
    for item in [url, resources.appendingPathComponent("Package.json"), binary] {
      guard SetupFiles.canonical(item)?.path == item.path else { throw invalid }
    }
    guard let plist = NSDictionary(contentsOf: contents.appendingPathComponent("Info.plist")),
      plist["CFBundleIdentifier"] as? String
        == product.installerIdentifier,
      plist["CFBundleExecutable"] as? String == "neural-setup",
      let minimum = plist["LSMinimumSystemVersion"] as? String, SuiteVersion.valid(minimum),
      Bundle(url: url)?.executableArchitectures?.contains(NSNumber(value: architecture)) == true,
      let package = try? Package.read(resources, listing: true), package.primary.product == product
    else { throw invalid }
    for entry in package.payloads {
      let archive = resources.appendingPathComponent(entry.product.rawValue + ".zip")
      guard SetupFiles.canonical(archive)?.path == archive.path else { throw invalid }
    }
    let primary = package.primary
    return Self(
      url: url, package: package, version: try SuiteVersion(primary.version, primary.build),
      hubVersion: try SuiteVersion(package.hub.version, package.hub.build), minimum: minimum,
      executableHash: try SetupFiles.digest(binary))
  }

  /// Review and installation are separate user actions. Never proceed if the
  /// package changed in between. Setup also checks every staged archive and app.
  func verifyForUse() throws {
    guard Self.supported(minimum) else {
      throw SetupError("\(product.name) needs macOS \(minimum) or later.")
    }
    try SetupFiles.verify(url, identifier: product.installerIdentifier)
    guard try Self.read(product, from: url.deletingLastPathComponent()) == self else {
      throw SetupError("The installer changed. Check for updates again.")
    }
  }

  func verifiedHubPlan(locations: InstallLocations) throws -> [InstallItem] {
    try verifyForUse()
    return try Installation.hubUpdatePlan(
      resources: resources, locations: locations, expected: package)
  }

  func verifiedSetup(locations: InstallLocations) throws -> Installation {
    try verifyForUse()
    let setup = try Installation(resources: resources, locations: locations)
    guard setup.package == package else { throw SetupError("Choose the installer again.") }
    return setup
  }
}

struct LibraryEntry: Identifiable {
  let product: Product
  var installed: SuiteVersion?
  var installedHashes = [String: String]()
  var installer: SuiteInstaller?
  var issue: String?
  var id: Product { product }
  func needs(_ candidate: SuiteVersion, hashes: [String: String]) -> Bool {
    guard let installed else { return true }
    return candidate > installed || (candidate == installed && installedHashes != hashes)
  }
  var update: Bool {
    guard installed != nil, let installer else { return false }
    return needs(installer.version, hashes: installer.package.primary.binaries)
  }
  var rebuild: Bool { update && installed == installer?.version }
}

struct AppLibrary {
  let folder: URL?
  let enrollment: Enrollment
  let entries: [LibraryEntry]
  var hasPackages: Bool { entries.contains { $0.installer != nil } }

  static func localDirectory(_ input: URL) throws -> URL {
    let invalid = SetupError("Choose the Installers folder from the Mac suite kit.")
    guard input.isFileURL, let url = SetupFiles.canonical(input),
      !url.pathComponents.contains("AppTranslocation"),
      try url.resourceValues(forKeys: [.volumeIsLocalKey]).volumeIsLocal == true
    else { throw invalid }
    if url.pathExtension.lowercased() == "app" { return url.deletingLastPathComponent() }
    let nested = url.appendingPathComponent("Installers")
    if (try? SetupFiles.present(nested)) == true { return nested }
    return url
  }

  static func read(locations: InstallLocations, folder: URL?, hub: URL) throws -> Self {
    try locations.check(locations.profile, create: false)
    let enrollment = try Enrollment.load(locations.enrollment)
    let actual = SetupFiles.canonical(hub)
    let source = try? folder.map { try localDirectory($0) }
    var entries = [LibraryEntry]()
    for product in Product.allCases {
      try Task.checkCancellation()
      var row = LibraryEntry(product: product)
      do {
        let current = product == .hub ? actual : enrollment.registeredApp(product)
        if let app = current, try SetupFiles.present(app) {
          let identity = try AppIdentity(app, product: product, destination: app, sdk: "")
          guard enrollment.contains(identity.entries) else {
            throw SetupError("The installed copy changed. Run its installer again.")
          }
          row.installed = try SuiteVersion(identity.version, identity.build)
          row.installedHashes = Dictionary(
            uniqueKeysWithValues: identity.entries.map { ($0.role, $0.sha256) })
        }
      } catch is CancellationError { throw CancellationError() } catch {
        row.issue = error.localizedDescription
      }
      if let source {
        do {
          row.installer = try SuiteInstaller.read(product, from: source)
        } catch is CancellationError { throw CancellationError() } catch {
          if row.issue == nil { row.issue = error.localizedDescription }
        }
      }
      entries.append(row)
    }
    return Self(folder: source ?? folder, enrollment: enrollment, entries: entries)
  }
}
