import CryptoKit
import Foundation

struct SetupError: LocalizedError {
  let errorDescription: String?
  init(_ message: String) { errorDescription = message }
}

enum Product: String, Codable, CaseIterable {
  case hub, chroma, vektor, audacity, ovp

  var name: String {
    switch self {
    case .hub: "Neural Hub"
    case .chroma: "NeuralChroma Mac"
    case .vektor: "NeuralVektor"
    case .audacity: "Audacity Studio"
    case .ovp: "OVP Studio"
    }
  }

  var file: String { name + ".app" }
  var identifier: String {
    switch self {
    case .hub: "studio.neural.hub.development"
    case .chroma: "org.neuralchroma.studio.swiftui"
    case .vektor: "com.aianddesign.neuralvektor"
    case .audacity: "org.audacityteam.audacity-studio"
    case .ovp: "org.ovp.studio.macos"
    }
  }

  var executable: String {
    switch self {
    case .hub: "neural-manager"
    case .chroma: "gimp-next-desktop"
    case .vektor: "NeuralVektor"
    case .audacity: "AudacityStudio"
    case .ovp: "OVPStudio"
    }
  }

  var binaries: [String: String] {
    self == .hub ? ["manager": executable, "broker": "neural-hubd", "help-runtime": "neural-help-model"] : [rawValue: executable]
  }
}

struct Enrollment: Codable, Equatable {
  struct Build: Codable, Equatable {
    let role: String
    let path: String
    let sha256: String
    let version: String
  }
  var domain = "development"
  var builds: [Build] = []

  static func load(_ file: URL) throws -> Self {
    if try !SetupFiles.present(file) { return Self() }
    let data = try Data(contentsOf: file)
    guard let state = try? JSONDecoder().decode(Self.self, from: data),
      state.domain == "development", Set(state.builds.map(\.role)).count == state.builds.count,
      Set(state.builds.map(\.path)).count == state.builds.count,
      state.builds.allSatisfy({ build in
        Product.allCases.contains { $0.binaries[build.role] != nil }
          && build.path.hasPrefix("/") && build.sha256.count == 64
      })
    else {
      throw SetupError("The existing Hub registration is unreadable. It has been left in place.")
    }
    return state
  }

  func contains(_ entries: [Build]) -> Bool {
    entries.allSatisfy { entry in
      builds.contains {
        $0.role == entry.role && $0.path == entry.path && $0.sha256 == entry.sha256
      }
    }
  }

  func registeredApp(_ product: Product) -> URL? {
    guard
      let build = builds.first(where: {
        $0.role == (product == .hub ? "manager" : product.rawValue)
      })
    else { return nil }
    let executable = URL(fileURLWithPath: build.path)
    let app = executable.deletingLastPathComponent().deletingLastPathComponent()
      .deletingLastPathComponent()
    guard app.pathExtension == "app",
      app.appendingPathComponent("Contents/MacOS/" + product.executable).path == build.path
    else { return nil }
    return app
  }

  mutating func register(_ entries: [Build]) throws {
    builds.removeAll { old in entries.contains(where: { $0.role == old.role }) }
    builds.append(contentsOf: entries)
    guard Set(builds.map(\.path)).count == builds.count else {
      throw SetupError("Two apps would share an executable. Check the installation folder.")
    }
  }
}

struct Payload: Decodable, Equatable {
  let product: Product
  let version: String
  let build: String
  let archiveSHA256: String
  let binaries: [String: String]
}

struct Package: Decodable, Equatable {
  let format: Int
  let channel: String
  let hubProtocol: String
  let hub: Payload
  let editor: Payload?

  var primary: Payload { editor ?? hub }
  var payloads: [Payload] { [hub] + [editor].compactMap { $0 } }

  // Build 9 is the first kit with both Apps and a registered model runtime.
  // Earlier managers may list that kit and open its own Hub setup after review.
  // They must never unpack it, omit a role or write its registration themselves.
  var needsNewHubInstaller: Bool {
    Set(hub.binaries.keys) != Set(Product.hub.binaries.keys)
  }

  static func read(_ resources: URL, listing: Bool = false) throws -> Self {
    let data = try Data(contentsOf: resources.appendingPathComponent("Package.json"))
    let package = try JSONDecoder().decode(Self.self, from: data)
    guard package.format == 1, package.channel == "development", package.hubProtocol == "1.0",
      package.hub.product == .hub, package.editor?.product != .hub,
      package.payloads.allSatisfy({ payload in
        guard payload.archiveSHA256.count == 64,
          payload.binaries.values.allSatisfy({ $0.count == 64 })
        else { return false }
        let roles = Set(payload.binaries.keys)
        if roles == Set(payload.product.binaries.keys) { return true }
        return listing && payload.product == .hub && payload.version == "0.2.0"
          && (Int(payload.build) ?? 0) >= 9 && roles == ["manager", "broker", "help-runtime"]
      })
    else { throw SetupError("This package requires a different version of the installer.") }
    return package
  }
}

enum SetupFiles {
  // Use the same canonical names as Rust's Path::canonicalize. Foundation
  // intentionally shortens /private/var to /var on some macOS versions.
  static func canonical(_ url: URL) -> URL? {
    guard let raw = realpath(url.path, nil) else { return nil }
    defer { free(raw) }
    return URL(fileURLWithPath: String(cString: raw))
  }

  static func present(_ file: URL) throws -> Bool {
    var info = stat()
    if lstat(file.path, &info) != 0 {
      if errno == ENOENT { return false }
      throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO)
    }
    guard info.st_mode & S_IFMT != S_IFLNK else {
      throw SetupError("A link is in the way at \(file.path). Move the link and try again.")
    }
    return true
  }

  static func digest(_ file: URL, cancellable: Bool = true) throws -> String {
    let reader = try FileHandle(forReadingFrom: file)
    defer { try? reader.close() }
    var h = SHA256()
    while let data = try reader.read(upToCount: 1 << 20), !data.isEmpty {
      if cancellable { try Task.checkCancellation() }
      h.update(data: data)
    }
    return h.finalize().map { String(format: "%02x", $0) }.joined()
  }

  static func run(_ tool: String, _ arguments: [String], failure: String, cancellable: Bool = true)
    throws
  {
    if cancellable { try Task.checkCancellation() }
    let job = Process()
    job.executableURL = URL(fileURLWithPath: tool)
    job.arguments = arguments
    job.environment = ["PATH": "/usr/bin:/bin:/usr/sbin:/sbin"]
    job.standardInput = FileHandle.nullDevice
    job.standardOutput = FileHandle.nullDevice
    job.standardError = FileHandle.nullDevice
    let done = DispatchSemaphore(value: 0)
    job.terminationHandler = { _ in done.signal() }
    try job.run()
    while done.wait(timeout: .now() + .milliseconds(100)) == .timedOut {
      if cancellable && Task.isCancelled && job.isRunning {
        job.terminate()
        break
      }
    }
    job.waitUntilExit()
    if cancellable { try Task.checkCancellation() }
    guard job.terminationReason == .exit, job.terminationStatus == 0 else {
      throw SetupError(failure)
    }
  }

  static func verify(_ bundle: URL, cancellable: Bool = true) throws {
    try run(
      "/usr/bin/codesign", ["--verify", "--strict", "--deep", bundle.path],
      failure:
        "\(bundle.lastPathComponent) failed verification. Get a fresh copy of the installer.",
      cancellable: cancellable
    )
  }
}

struct AppIdentity {
  let version: String
  let build: String
  let hubProtocol: String?
  let entries: [Enrollment.Build]

  init(_ url: URL, product: Product, destination: URL, sdk: String, cancellable: Bool = true) throws
  {
    let changed = SetupError("Can’t verify \(url.lastPathComponent). Move it aside and try again.")
    guard url.path == SetupFiles.canonical(url)?.path,
      let info = NSDictionary(contentsOf: url.appendingPathComponent("Contents/Info.plist")),
      info["CFBundleIdentifier"] as? String == product.identifier,
      info["CFBundleExecutable"] as? String == product.executable,
      let version = info["CFBundleShortVersionString"] as? String,
      let build = info["CFBundleVersion"] as? String
    else { throw changed }
    try SetupFiles.verify(url, cancellable: cancellable)
    self.version = version
    self.build = build
    hubProtocol = info["NeuralHubProtocol"] as? String
    // The app library and shared help builds both used build 7. Only the
    // former lacks a helper. Verify its signed, registered manager and broker.
    var binaries = product.binaries
    if product == .hub && version == "0.2.0", let number = Int(build), number < 8,
      !FileManager.default.fileExists(atPath: url.appendingPathComponent("Contents/MacOS/neural-help-model").path) {
      binaries.removeValue(forKey: "help-runtime")
    }
    entries = try binaries.sorted(by: { $0.key < $1.key }).map { role, name in
      let path = "Contents/MacOS/" + name
      let file = url.appendingPathComponent(path)
      guard SetupFiles.canonical(file)?.path == file.path,
        FileManager.default.isExecutableFile(atPath: file.path)
      else { throw changed }
      return Enrollment.Build(
        role: role, path: destination.appendingPathComponent(path).path,
        sha256: try SetupFiles.digest(file, cancellable: cancellable), version: sdk)
    }
  }

  func matches(_ payload: Payload) -> Bool {
    version == payload.version && build == payload.build
      && entries.count == payload.binaries.count
      && entries.allSatisfy { payload.binaries[$0.role] == $0.sha256 }
  }

  func newer(than payload: Payload) -> Bool {
    let order = version.compare(payload.version, options: .numeric)
    return order == .orderedDescending
      || (order == .orderedSame
        && build.compare(payload.build, options: .numeric) == .orderedDescending)
  }
}
