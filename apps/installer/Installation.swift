import AppKit
import Darwin
import Foundation

struct InstallLocations {
  let applications: URL
  let profile: URL
  let otherHubFolders: [URL]

  static var current: InstallLocations {
    let fm = FileManager.default
    #if !SUITE_DISTRIBUTION
      // Match the development broker's isolated profile. A test manager must
      // never install into the real Applications folder.
      if let path = ProcessInfo.processInfo.environment["NEURAL_HUB_DEV_ROOT"],
        path.hasPrefix("/"), path != "/"
      {
        let root = URL(fileURLWithPath: path, isDirectory: true)
        let profile = SetupFiles.canonical(root) ?? root
        return InstallLocations(
          applications: profile.appendingPathComponent("Applications", isDirectory: true),
          profile: profile, otherHubFolders: [])
      }
    #endif
    let home =
      SetupFiles.canonical(fm.homeDirectoryForCurrentUser) ?? fm.homeDirectoryForCurrentUser
    let apps = home.appendingPathComponent("Applications", isDirectory: true)
    #if SUITE_DISTRIBUTION
      let suite = apps.appendingPathComponent("Neural Creative Suite", isDirectory: true)
      return InstallLocations(
        applications: suite,
        profile: home.appendingPathComponent(
          "Library/Application Support/NeuralHub", isDirectory: true),
        otherHubFolders: [])
    #else
      let suite = apps.appendingPathComponent(
        "Neural Creative Suite Development", isDirectory: true)
      // Preserve old developer installations without sharing the distribution directory.
      let previous = apps.appendingPathComponent("Neural Hub Pilot", isDirectory: true)
      let usePrevious =
        !fm.fileExists(atPath: suite.path)
        && fm.fileExists(atPath: previous.appendingPathComponent(Product.hub.file).path)
      return InstallLocations(
        applications: usePrevious ? previous : suite,
        profile: home.appendingPathComponent(
          "Library/Application Support/NeuralHub-development", isDirectory: true),
        otherHubFolders: [apps, URL(fileURLWithPath: "/Applications", isDirectory: true)])
    #endif
  }

  var enrollment: URL { profile.appendingPathComponent("enrollment.json") }

  private var sourceFile: URL { profile.appendingPathComponent("installer-folder.txt") }

  func rememberInstallers(_ directory: URL, automatic: Bool = false) throws {
    try check(profile, create: true)
    guard let folder = SetupFiles.canonical(directory), folder.path != "/",
      !folder.pathComponents.contains("AppTranslocation"),
      let values = try? folder.resourceValues(forKeys: [.isDirectoryKey, .volumeIsLocalKey]),
      values.isDirectory == true, values.volumeIsLocal == true
    else { throw SetupError("Choose the Installers folder on a local disk.") }
    // A standalone installer copied to Downloads must not replace a complete
    // kit. An explicit choice in Apps always wins.
    if automatic {
      guard !folder.pathComponents.contains(where: { $0.hasPrefix(".suite-download-") }) else {
        return
      }
      let count = Self.packageCount(in: folder)
      guard count > 0 else { return }
      if let saved = installerFolder, saved.path != folder.path,
        Self.packageCount(in: saved) > count
      {
        return
      }
    }
    _ = try SetupFiles.present(sourceFile)
    try Data(folder.path.utf8).write(to: sourceFile, options: .atomic)
  }

  static func packageCount(in folder: URL) -> Int {
    guard !folder.pathComponents.contains("AppTranslocation"),
      SetupFiles.canonical(folder)?.path == folder.path,
      (try? folder.resourceValues(forKeys: [.volumeIsLocalKey]).volumeIsLocal) == true
    else { return 0 }
    return Product.allCases.filter { product in
      let contents = folder.appendingPathComponent(
        "Install " + product.file + "/Contents/Resources")
      guard let package = try? Package.read(contents, listing: true),
        package.primary.product == product
      else {
        return false
      }
      return package.payloads.allSatisfy {
        (try? SetupFiles.present(contents.appendingPathComponent($0.product.rawValue + ".zip")))
          == true
      }
    }.count
  }

  var installerFolder: URL? {
    guard (try? check(profile, create: false)) != nil,
      (try? SetupFiles.present(sourceFile)) == true,
      let path = try? String(contentsOf: sourceFile, encoding: .utf8), path.hasPrefix("/"),
      path != "/", path.utf8.count < 4096, !path.contains("/AppTranslocation/")
    else { return nil }
    return URL(fileURLWithPath: path, isDirectory: true)
  }

  func check(_ directory: URL, create: Bool) throws {
    let exists = try SetupFiles.present(directory)
    if !exists {
      if !create { return }
      try FileManager.default.createDirectory(
        at: directory, withIntermediateDirectories: true,
        attributes: [.posixPermissions: 0o700])
    }
    var info = stat()
    guard SetupFiles.canonical(directory)?.path == directory.path,
      lstat(directory.path, &info) == 0, info.st_mode & S_IFMT == S_IFDIR,
      info.st_uid == geteuid(), info.st_mode & 0o077 == 0
    else {
      throw SetupError(
        "Setup needs a private folder owned by your Mac account at \(directory.path).")
    }
  }
}

private final class InstallLock {
  private let fd: Int32
  init(_ file: URL, message: String) throws {
    let fd = open(file.path, O_RDWR | O_CREAT | O_NOFOLLOW | O_CLOEXEC, 0o600)
    var info = stat()
    guard fd >= 0, fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
      info.st_nlink == 1, info.st_uid == geteuid(), flock(fd, LOCK_EX | LOCK_NB) == 0
    else {
      if fd >= 0 { close(fd) }
      throw SetupError(message)
    }
    self.fd = fd
  }
  deinit { close(fd) }
}

struct InstallItem {
  enum Action: String {
    case add = "Install"
    case update = "Update"
    case keep = "Already installed"
  }
  let payload: Payload
  let target: URL
  let action: Action
  let existing: AppIdentity?
  var product: Product { payload.product }
}

struct Installation {
  let locations: InstallLocations
  let resources: URL
  let package: Package
  private let fm = FileManager.default

  init(resources: URL, locations: InstallLocations = .current) throws {
    try self.init(resources: resources, locations: locations, listing: false)
  }

  private init(resources: URL, locations: InstallLocations, listing: Bool) throws {
    self.resources = resources
    self.locations = locations
    package = try Package.read(resources, listing: listing)
  }

  // No writable installation object escapes this check. Only the matching
  // standalone Hub installer may apply a reviewed upgrade to the running Hub.
  static func hubUpdatePlan(resources: URL, locations: InstallLocations, expected: Package) throws
    -> [InstallItem]
  {
    let setup = try Self(resources: resources, locations: locations, listing: true)
    guard setup.package.editor == nil, setup.package == expected else {
      throw SetupError("The Hub installer changed. Check for updates again.")
    }
    return try setup.plan()
  }

  private func inspect(_ payload: Payload, previous: Enrollment) throws -> InstallItem {
    let product = payload.product
    let destination = locations.applications.appendingPathComponent(product.file)
    let registered = previous.registeredApp(product)
    var candidates = [registered, destination].compactMap { $0 }
    if product == .hub {
      candidates += locations.otherHubFolders.map { $0.appendingPathComponent(product.file) }
    }
    var visited: Set<String> = []
    for url in candidates where visited.insert(url.path).inserted {
      guard try SetupFiles.present(url) else { continue }
      let managed = url.path == destination.path
      // A stable installation, a foreign bundle, or a different editor build
      // outside the managed suite folder must never be overwritten by setup.
      let app: AppIdentity
      do {
        app = try AppIdentity(url, product: product, destination: url, sdk: package.sdk)
      } catch is CancellationError { throw CancellationError() } catch {
        if managed {
          #if SUITE_DISTRIBUTION
            throw SetupError(
              "A different or damaged copy is already at \(url.path). Quit the suite, move the existing copy to a backup folder in Finder and try again."
            )
          #else
            throw error
          #endif
        }
        continue
      }
      let known = previous.contains(app.entries)
      let compatible = product != .hub || app.hubProtocol == package.hubProtocol
      if compatible && (app.matches(payload) || (known && app.newer(than: payload))) {
        return InstallItem(payload: payload, target: url, action: .keep, existing: app)
      }
      if known && app.newer(than: payload) {
        throw SetupError(
          "A newer version of \(product.name) is installed. Get a compatible installer.")
      }
      guard managed else { continue }
      guard known else {
        throw SetupError(
          "An unrecognized copy of \(product.name) is at \(url.path). Move it aside and retry.")
      }
      return InstallItem(payload: payload, target: url, action: .update, existing: app)
    }
    return InstallItem(payload: payload, target: destination, action: .add, existing: nil)
  }

  func plan() throws -> [InstallItem] {
    try locations.check(locations.profile, create: false)
    try locations.check(locations.applications, create: false)
    let state = try Enrollment.load(locations.enrollment)
    return try package.payloads.map { try inspect($0, previous: state) }
  }

  private func unpack(_ item: InstallItem, into work: URL) throws -> AppIdentity {
    let source = resources.appendingPathComponent(item.product.rawValue + ".zip")
    guard try SetupFiles.present(source),
      try SetupFiles.digest(source) == item.payload.archiveSHA256
    else {
      throw SetupError("The \(item.product.name) package is damaged. Download the installer again.")
    }
    let stage = work.appendingPathComponent(item.product.rawValue, isDirectory: true)
    try fm.createDirectory(at: stage, withIntermediateDirectories: false)
    try SetupFiles.run(
      "/usr/bin/ditto", ["-x", "-k", source.path, stage.path],
      failure: "Couldn’t unpack \(item.product.name). Check available space and try again.")
    let app = stage.appendingPathComponent(item.product.file)
    let identity = try AppIdentity(
      app, product: item.product, destination: item.target, sdk: package.sdk)
    guard identity.matches(item.payload),
      item.product != .hub || identity.hubProtocol == package.hubProtocol
    else {
      throw SetupError("The included \(item.product.name) doesn’t match this installer.")
    }
    return identity
  }

  private func brokerLock() throws -> InstallLock {
    try InstallLock(
      locations.profile.appendingPathComponent("owner.lock"),
      message:
        "Quit Neural Hub and the editors, then try again after the background service closes. This can take up to five minutes."
    )
  }

  func needsRecovery() throws -> Bool {
    try locations.check(locations.applications, create: false)
    return try !InstallTransaction.pending(in: locations).isEmpty
  }

  private func recoverPending() throws {
    for work in try InstallTransaction.pending(in: locations) {
      let transaction = try InstallTransaction.load(work)
      let lock =
        try transaction.changes.contains(where: { $0.product == .hub }) ? brokerLock() : nil
      defer { withExtendedLifetime(lock) {} }
      try transaction.recover(in: locations, work: work)
      try fm.removeItem(at: work)
    }
  }

  // Both installers take the same lock. All payloads are fully verified before
  // touching installed apps. The Hub is moved first and registration is last.
  func install(keepingHub activeHub: URL? = nil, progress: (String) -> Void = { _ in }) throws
    -> [InstallItem]
  {
    try Task.checkCancellation()
    try locations.check(locations.profile, create: true)
    let setupLock = try InstallLock(
      locations.profile.appendingPathComponent("setup.lock"),
      message: "Another installer is running. Let it finish and try again.")
    defer { withExtendedLifetime(setupLock) {} }
    try locations.check(locations.applications, create: true)
    try recoverPending()
    let original = try Enrollment.load(locations.enrollment)
    let items = try package.payloads.map { try inspect($0, previous: original) }
    // The running manager can add or replace an editor, never itself. Recheck
    // under the setup lock because the on-screen plan may now be stale.
    if let activeHub {
      guard package.editor != nil, let hub = items.first, hub.action == .keep,
        let entries = hub.existing?.entries, original.contains(entries),
        hub.target.path == SetupFiles.canonical(activeHub)?.path
      else {
        throw SetupError("Update Neural Hub with the standalone installer, then try again.")
      }
    }
    var next = original
    let work = locations.applications.appendingPathComponent(".setup-" + UUID().uuidString)
    try fm.createDirectory(
      at: work, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
    var preserveWork = false
    defer { if !preserveWork { try? fm.removeItem(at: work) } }
    try InstallTransaction(previous: original, next: original, changes: []).save(work)
    var changes = [InstallTransaction.Change]()
    for item in items {
      try Task.checkCancellation()
      progress("Checking " + item.product.name + "…")
      let identity: AppIdentity
      if item.action == .keep, let existing = item.existing {
        identity = existing
      } else {
        identity = try unpack(item, into: work)
        let staged = work.appendingPathComponent(item.product.rawValue).appendingPathComponent(
          item.product.file)
        guard let number = try InstallTransaction.fileID(staged) else {
          throw InstallTransaction.interrupted
        }
        let old = try InstallTransaction.fileID(item.target)
        guard (old != nil) == (item.action == .update) else {
          throw SetupError("The destination changed during setup.")
        }
        changes.append(.init(product: item.product, old: old, staged: number))
      }
      if !original.contains(identity.entries) {
        #if SUITE_DISTRIBUTION
          var entries = identity.entries
          for index in entries.indices {
            let role = entries[index].role
            entries[index].proof = item.payload.authorizations?[role]
            guard SetupChannel.authorized(entries[index], in: locations.applications) else {
              throw SetupError("Hub couldn’t verify the registration for \(item.product.name).")
            }
          }
          try next.register(entries)
        #else
          try next.register(identity.entries)
        #endif
      }
    }

    var brokerLock: InstallLock?
    let hubRoles = Product.hub.binaries.keys
    if original.builds.filter({ hubRoles.contains($0.role) })
      != next.builds.filter({ hubRoles.contains($0.role) })
      || items[0].action != .keep
    {
      brokerLock = try self.brokerLock()
    }
    defer { withExtendedLifetime(brokerLock) {} }
    guard try original == Enrollment.load(locations.enrollment) else {
      throw SetupError("Installed apps changed during setup. Try again.")
    }
    let transaction = InstallTransaction(previous: original, next: next, changes: changes)
    try transaction.save(work)
    try Task.checkCancellation()
    // A late Cancel must not interrupt the swap. Finish the signature and
    // identity checks, then either commit or restore both previous bundles.
    progress("Finishing installation…")
    do {
      for item in items {
        if item.action != .keep {
          if item.action == .update {
            let current = try AppIdentity(
              item.target, product: item.product, destination: item.target,
              sdk: package.sdk,
              cancellable: false
            )
            guard current.entries == item.existing?.entries else {
              throw SetupError("The installed app changed during setup. Try again.")
            }
            let old = work.appendingPathComponent("previous-" + item.product.file)
            try InstallTransaction.ensureClosed(item.product, [item.target])
            try fm.moveItem(at: item.target, to: old)
            try InstallTransaction.ensureClosed(item.product, [item.target, old])
          }
          let staged = work.appendingPathComponent(item.product.rawValue).appendingPathComponent(
            item.product.file)
          try fm.moveItem(at: staged, to: item.target)
        }
        let final = try AppIdentity(
          item.target, product: item.product, destination: item.target, sdk: package.sdk,
          cancellable: false)
        guard next.contains(final.entries) else {
          throw SetupError("The installed app changed. Try again.")
        }
      }
      guard try Enrollment.load(locations.enrollment) == original else {
        throw SetupError("Another app changed the registration. Try again.")
      }
      for item in items where item.action == .update {
        try InstallTransaction.ensureClosed(
          item.product, [item.target, work.appendingPathComponent("previous-" + item.product.file)])
      }
      if original != next {
        try JSONEncoder().encode(next).write(to: locations.enrollment, options: .atomic)
      }
      return items
    } catch {
      do {
        try transaction.recover(in: locations, work: work)
      } catch {
        preserveWork = true
        throw SetupError(
          "Quit the suite apps and run this installer again to finish recovery. Setup saved the files in \(work.path)."
        )
      }
      throw error
    }
  }
}
