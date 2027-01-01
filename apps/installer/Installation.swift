import AppKit
import Darwin
import Foundation

struct InstallLocations {
  let applications: URL
  let profile: URL
  let otherHubFolders: [URL]
  var shared = false

  #if SUITE_DISTRIBUTION
    static let machineFolder = URL(fileURLWithPath: "/Applications/Neural Creative Suite", isDirectory: true)

    static func distribution(shared: Bool) -> InstallLocations {
      let fm = FileManager.default
      let home = SetupFiles.canonical(fm.homeDirectoryForCurrentUser) ?? fm.homeDirectoryForCurrentUser
      return InstallLocations(
        applications: shared ? machineFolder : home.appendingPathComponent("Applications/Neural Creative Suite", isDirectory: true),
        profile: home.appendingPathComponent("Library/Application Support/NeuralHub", isDirectory: true),
        otherHubFolders: [], shared: shared)
    }

    // Keep an existing installation in place unless the owner chooses to move it.
    static var defaultShared: Bool {
      let fm = FileManager.default
      let personal = distribution(shared: false)
      if fm.fileExists(atPath: personal.applications.appendingPathComponent(Product.hub.file).path) {
        return false
      }
      return fm.fileExists(atPath: machineFolder.path) || fm.isWritableFile(atPath: "/Applications")
    }
  #endif

  static var current: InstallLocations {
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
    #if SUITE_DISTRIBUTION
      return distribution(shared: Bundle.main.bundleURL.deletingLastPathComponent().path == machineFolder.path)
    #else
      let fm = FileManager.default
      let home =
        SetupFiles.canonical(fm.homeDirectoryForCurrentUser) ?? fm.homeDirectoryForCurrentUser
      let apps = home.appendingPathComponent("Applications", isDirectory: true)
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

  var enrollment: URL {
    shared ? applications.appendingPathComponent(Enrollment.machineFile) :
      profile.appendingPathComponent("enrollment.json")
  }

  var personal: InstallLocations {
    let home = (0..<3).reduce(profile) { value, _ in value.deletingLastPathComponent() }
    return InstallLocations(applications: home.appendingPathComponent("Applications/Neural Creative Suite"),
                            profile: profile, otherHubFolders: [])
  }

  func publish(_ next: Enrollment, from work: URL) throws {
    let file = work.appendingPathComponent("approved.json")
    try JSONEncoder().encode(next).write(to: file, options: .withoutOverwriting)
    // The shared record contains only signed binary identities. All user
    // settings, databases, download paths and tokens remain in the profile.
    guard chmod(file.path, shared ? 0o644 : 0o600) == 0,
          rename(file.path, enrollment.path) == 0 else {
      throw SetupError("Couldn’t save app registration. Check available space and try again.")
    }
  }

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
    if shared && directory.path == applications.path {
      let error = SetupError("Install for all users from the Mac account that manages this folder, or choose Only me.")
      let parent = directory.deletingLastPathComponent()
      guard SetupFiles.canonical(parent)?.path == parent.path else { throw error }
      if try !SetupFiles.present(directory) {
        guard FileManager.default.isWritableFile(atPath: parent.path) else { throw error }
        if !create { return }
        guard mkdir(directory.path, 0o755) == 0, chmod(directory.path, 0o755) == 0 else { throw error }
      }
      var info = stat()
      guard SetupFiles.canonical(directory)?.path == directory.path,
            lstat(directory.path, &info) == 0, info.st_mode & S_IFMT == S_IFDIR,
            info.st_mode & 0o777 == 0o755,
            !create || info.st_uid == geteuid() else { throw error }
      return
    }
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

final class InstallLock {
  private let fd: Int32
  init(_ file: URL, shared: Bool = false, message: String,
       whileBusy: (() throws -> Void)? = nil) throws {
    let access: mode_t = shared ? 0o644 : 0o600
    let fd = open(file.path, O_RDWR | O_CREAT | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK, access)
    var info = stat()
    guard fd >= 0, fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG,
      info.st_nlink == 1, info.st_uid == geteuid(),
      !shared || fchmod(fd, access) == 0
    else {
      if fd >= 0 { close(fd) }
      throw SetupError(message)
    }
    do {
      while flock(fd, LOCK_EX | LOCK_NB) != 0 {
        guard errno == EWOULDBLOCK, let whileBusy else { throw SetupError(message) }
        try whileBusy()
        Thread.sleep(forTimeInterval: 0.1)
      }
    } catch {
      close(fd)
      throw error
    }
    self.fd = fd
  }
  deinit { close(fd) }
}

// Hold the request and all service locks through the final receipt write or
// rollback. Never signal a PID. Only the service can tell if work is in flight.
struct ServicePause {
  private let locks: [InstallLock]

  static func requiresLegacyWait(_ candidates: [URL], shared: Bool) -> Bool {
    // A running pre-17 broker may have outlived its original app bundle.
    // Never assume an unreadable personal install supports the new protocol.
    var known = false
    for url in candidates {
      if let metadata = NSDictionary(contentsOf: url.appendingPathComponent("Contents/Info.plist")),
         let build = (metadata["CFBundleVersion"] as? String).flatMap(Int.init) {
        if build < 17 { return true }
        known = true
      }
    }
    return !known && !shared
  }

  init(_ locations: InstallLocations, legacy: Bool, progress: @escaping (String) -> Void,
       waitLimit: TimeInterval? = nil) throws {
    let profile = locations.profile
    let busy = "Another installer is running. Let it finish and try again."
    // A broker briefly takes a shared lock to observe this request. Do not
    // treat a simultaneous poll as a competing setup.
    func request(_ directory: URL, shared: Bool) throws -> InstallLock {
      let until = ProcessInfo.processInfo.systemUptime + 0.5
      return try InstallLock(directory.appendingPathComponent(".neural-update.lock"),
                             shared: shared, message: busy) {
        try Task.checkCancellation()
        if ProcessInfo.processInfo.systemUptime >= until { throw SetupError(busy) }
      }
    }
    var held = [try request(profile, shared: false)]
    if locations.shared {
      held.append(try request(locations.applications, shared: true))
    }
    let started = ProcessInfo.processInfo.systemUptime
    var lastNotice = -1
    func waiting() throws {
      try Task.checkCancellation()
      let elapsed = ProcessInfo.processInfo.systemUptime - started
      if lastNotice != Int(elapsed) {
        lastNotice = Int(elapsed)
        for product in Product.allCases {
          var apps = [locations.applications.appendingPathComponent(product.file)]
          if locations.shared {
            apps.append(locations.personal.applications.appendingPathComponent(product.file))
          }
          try InstallTransaction.ensureClosed(product, apps)
        }
        if legacy {
          progress("The older service closes after five idle minutes. Setup retries automatically for up to ten minutes. Waited \(lastNotice)s.")
        } else {
          progress("Waiting for Neural Hub to finish its current work…")
        }
      }
      if elapsed >= (waitLimit ?? (legacy ? 600 : 8)) {
        throw SetupError(locations.shared
          ? "Neural Hub is still in use. Let active jobs finish and quit the suite in all Mac accounts, then try again."
          : "Neural Hub is still in use. Let active jobs finish and quit Hub and the editors with ⌘Q, then try again.")
      }
    }
    let unavailable = "Setup couldn’t check the background service. Check the installation folder and try again."
    if locations.shared {
      held.append(try InstallLock(
        locations.applications.appendingPathComponent(".neural-service.lock"),
        shared: true, message: unavailable, whileBusy: waiting))
    }
    held.append(try InstallLock(profile.appendingPathComponent("owner.lock"),
      message: unavailable, whileBusy: waiting))
    locks = held
  }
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
  private var personalSnapshot: Enrollment?
  private var companions: [(payload: Payload, resources: URL)] = []
  var migrating: Bool { personalSnapshot != nil }
  private var payloads: [Payload] { package.payloads + companions.map(\.payload) }

  init(resources: URL, locations: InstallLocations = .current) throws {
    try self.init(resources: resources, locations: locations, listing: false)
  }

  private init(resources: URL, locations: InstallLocations, listing: Bool) throws {
    self.resources = resources
    self.locations = locations
    package = try Package.read(resources, listing: listing)
  }

  #if SUITE_DISTRIBUTION
    // Only standalone setup offers migration. A running manager must never
    // silently change install scope when adding an editor or checking updates.
    func movingPersonalApps(using directory: URL) throws -> Installation {
      guard locations.shared else { return self }
      let old = locations.personal
      try old.check(old.profile, create: false)
      let snapshot = try Enrollment.load(old.enrollment)
      guard !snapshot.builds.isEmpty, try SetupFiles.present(old.applications) else { return self }
      var setup = self
      setup.personalSnapshot = snapshot
      for product in Product.allCases where snapshot.registeredApp(product) != nil {
        guard try SetupFiles.present(old.applications.appendingPathComponent(product.file)) else { continue }
        if package.payloads.contains(where: { $0.product == product }) { continue }
        let installer = directory.appendingPathComponent("Install " + product.file)
        let source = installer.appendingPathComponent("Contents/Resources")
        guard try SetupFiles.present(installer), SetupFiles.canonical(installer)?.path == installer.path,
          let other = try? Package.read(source), let editor = other.editor,
          other.hub == package.hub, editor.product == product
        else {
          throw SetupError("Moving your apps requires the complete Mac kit. Choose its Installers folder to include \(product.name), or select Only me to update in place.")
        }
        try SetupFiles.verify(installer, identifier: product.installerIdentifier)
        guard let plist = NSDictionary(contentsOf: installer.appendingPathComponent("Contents/Info.plist")),
          let minimum = plist["LSMinimumSystemVersion"] as? String,
          minimum.compare(ProcessInfo.processInfo.operatingSystemVersionStringForSetup, options: .numeric) != .orderedDescending
        else { throw SetupError("This Mac doesn’t meet the requirements for \(product.name). Choose Only me to keep your current installation.") }
        setup.companions.append((editor, source))
      }
      return setup
    }
  #endif

  private func checkPersonalApps(closed: Bool, cancellable: Bool = true) throws {
    guard let snapshot = personalSnapshot else { return }
    let old = locations.personal
    try old.check(old.applications, create: false)
    guard try Enrollment.load(old.enrollment) == snapshot,
      try InstallTransaction.pending(in: old).isEmpty
    else { throw SetupError("Your personal installation changed. Finish any pending update and try again.") }
    var expected: Set<String> = [".DS_Store", ".localized"]
    for payload in payloads {
      let product = payload.product
      guard let url = snapshot.registeredApp(product) else { continue }
      guard try SetupFiles.present(url) else { continue }
      expected.insert(product.file)
      guard url.path == old.applications.appendingPathComponent(product.file).path else {
        throw SetupError("Check the location of \(product.name) before moving it.")
      }
      if closed { try InstallTransaction.ensureClosed(product, [url]) }
      let app = try AppIdentity(url, product: product, destination: url, sdk: package.sdk,
                                cancellable: cancellable)
      guard snapshot.contains(app.entries), !app.newer(than: payload) else {
        throw SetupError("\(product.name) is newer or has changed. Get the latest complete Mac kit.")
      }
    }
    guard try Set(fm.contentsOfDirectory(atPath: old.applications.path)).isSubset(of: expected) else {
      throw SetupError("The personal suite folder contains other files. Move those files out before switching, or choose Only me.")
    }
  }

  private func archivePersonalApps() throws {
    guard migrating else { return }
    let old = locations.personal
    // The shared receipt is already committed and verified. Never delete
    // the user's old apps. One same-volume rename keeps the complete set
    // recoverable outside the launchable Applications folders.
    try checkPersonalApps(closed: true, cancellable: false)
    let archive = old.profile.appendingPathComponent("Previous Suite \(UUID().uuidString).noindex")
    guard renamex_np(old.applications.path, archive.path, UInt32(RENAME_EXCL)) == 0 else {
      throw SetupError("The shared apps are ready. Setup couldn’t move the personal copies to a backup. Quit the suite and retry the move.")
    }
    let receipt = archive.appendingPathComponent("Previous Registration.json")
    if renamex_np(old.enrollment.path, receipt.path, UInt32(RENAME_EXCL)) != 0 {
      _ = renamex_np(archive.path, old.applications.path, UInt32(RENAME_EXCL))
      throw SetupError("The shared apps are ready. Setup couldn’t archive the personal registration. Your original apps have been kept.")
    }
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
    try checkPersonalApps(closed: false)
    return try payloads.map { try inspect($0, previous: state) }
  }

  private func unpack(_ item: InstallItem, into work: URL) throws -> AppIdentity {
    let payloadFolder = companions.first { $0.payload == item.payload }?.resources ?? resources
    let source = payloadFolder.appendingPathComponent(item.product.rawValue + ".zip")
    guard try SetupFiles.present(source),
      try SetupFiles.digest(source) == item.payload.archiveSHA256
    else {
      throw SetupError("The \(item.product.name) package is damaged. Download the installer again.")
    }
    let stage = work.appendingPathComponent(item.product.rawValue, isDirectory: true)
    try fm.createDirectory(at: stage, withIntermediateDirectories: false)
    var arguments = ["-x", "-k"]
    #if SUITE_DISTRIBUTION
      // The archive is a resource inside a verified installer. Do not inherit
      // the outer download's origin on a nested product. Gatekeeper assesses
      // each signed application below, before it can leave private staging.
      arguments.append("--noqtn")
    #endif
    try SetupFiles.run(
      "/usr/bin/ditto", arguments + [source.path, stage.path],
      failure: "Couldn’t unpack \(item.product.name). Check available space and try again.")
    let app = stage.appendingPathComponent(item.product.file)
    if locations.shared { try makeReadable(app) }
    let identity = try AppIdentity(
      app, product: item.product, destination: item.target, sdk: package.sdk)
    guard identity.matches(item.payload),
      item.product != .hub || identity.hubProtocol == package.hubProtocol
    else {
      throw SetupError("The included \(item.product.name) doesn’t match this installer.")
    }
    #if SUITE_DISTRIBUTION
      try SetupFiles.run("/usr/sbin/spctl", ["--assess", "--type", "execute", app.path],
        failure: "macOS couldn’t approve \(item.product.name). Get the signed installer from Neural Creative Suite and try again.")
    #endif
    return identity
  }

  private func makeReadable(_ app: URL) throws {
    // Do not publish the installer's restrictive umask. Only normalize the
    // staged application, never the containing folder, user files or aliases.
    let failure = SetupError("Couldn’t prepare the app for all Mac accounts.")
    func setMode(_ file: URL) throws {
      var info = stat()
      guard lstat(file.path, &info) == 0 else { throw failure }
      if info.st_mode & S_IFMT == S_IFLNK {
        guard SetupFiles.canonical(file)?.path.hasPrefix(app.path + "/") == true else { throw failure }
        return
      }
      let folder = info.st_mode & S_IFMT == S_IFDIR
      guard folder || (info.st_mode & S_IFMT == S_IFREG && info.st_nlink == 1) else { throw failure }
      let mode: mode_t = folder || info.st_mode & 0o111 != 0 ? 0o755 : 0o644
      if info.st_mode & 0o7777 != mode, chmod(file.path, mode) != 0 { throw failure }
    }
    try setMode(app)
    var failed = false
    guard let contents = fm.enumerator(at: app, includingPropertiesForKeys: nil,
      errorHandler: { _, _ in failed = true; return false }) else { throw failure }
    for case let file as URL in contents {
      try Task.checkCancellation()
      try setMode(file)
    }
    if failed { throw failure }
  }

  private func brokerLock(_ progress: @escaping (String) -> Void) throws -> ServicePause {
    let hub = locations.applications.appendingPathComponent(Product.hub.file)
    let registered = try Enrollment.load(locations.enrollment).registeredApp(.hub)
    var candidates = [registered, hub].compactMap { $0 }
    if locations.shared {
      let personal = locations.personal
      if let previous = try? Enrollment.load(personal.enrollment).registeredApp(.hub) {
        candidates.insert(previous, at: 0)
      }
      candidates.append(personal.applications.appendingPathComponent(Product.hub.file))
    }
    try InstallTransaction.ensureClosed(.hub, candidates)
    let legacy = ServicePause.requiresLegacyWait(candidates, shared: locations.shared)
      || (locations.shared && FileManager.default.fileExists(atPath: locations.personal.enrollment.path)
          && ServicePause.requiresLegacyWait([locations.personal.applications.appendingPathComponent(Product.hub.file)], shared: false))
    return try ServicePause(locations, legacy: legacy, progress: progress)
  }

  func needsRecovery() throws -> Bool {
    try locations.check(locations.applications, create: false)
    return try !InstallTransaction.pending(in: locations).isEmpty
  }

  private func recoverPending(_ progress: @escaping (String) -> Void) throws {
    for work in try InstallTransaction.pending(in: locations) {
      let transaction = try InstallTransaction.load(work)
      let lock =
        try transaction.changes.contains(where: { $0.product == .hub }) ? brokerLock(progress) : nil
      defer { withExtendedLifetime(lock) {} }
      let reserve = AppReplacement()
      defer { withExtendedLifetime(reserve) {} }
      for change in transaction.changes {
        try reserve.reserve(change.product, at: locations.applications.appendingPathComponent(change.product.file))
        try reserve.reserve(change.product, at: work.appendingPathComponent("previous-" + change.product.file))
      }
      try transaction.recover(in: locations, work: work)
      try fm.removeItem(at: work)
    }
  }

  // Both installers take the same lock. All payloads are fully verified before
  // touching installed apps. The Hub is moved first and registration is last.
  func install(keepingHub activeHub: URL? = nil, progress: @escaping (String) -> Void = { _ in }) throws
    -> [InstallItem]
  {
    try Task.checkCancellation()
    try locations.check(locations.profile, create: true)
    let setupLock = try InstallLock(
      locations.profile.appendingPathComponent("setup.lock"),
      message: "Another installer is running. Let it finish and try again.")
    defer { withExtendedLifetime(setupLock) {} }
    try locations.check(locations.applications, create: true)
    let machineLock = try locations.shared ? InstallLock(
      locations.applications.appendingPathComponent(".neural-setup.lock"),
      message: "Another installer is updating the shared apps. Let it finish and try again.") : nil
    defer { withExtendedLifetime(machineLock) {} }
    try recoverPending(progress)
    let original = try Enrollment.load(locations.enrollment)
    try checkPersonalApps(closed: true)
    let items = try payloads.map { try inspect($0, previous: original) }
    // The running manager can add or replace an editor, never itself. Recheck
    // under the setup lock because the on-screen plan may now be stale.
    if let activeHub {
      guard !migrating, package.editor != nil, let hub = items.first, hub.action == .keep,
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

    var brokerLock: ServicePause?
    let hubRoles = Product.hub.binaries.keys
    if original.builds.filter({ hubRoles.contains($0.role) })
      != next.builds.filter({ hubRoles.contains($0.role) })
      || items[0].action != .keep || migrating
    {
      brokerLock = try self.brokerLock(progress)
    }
    defer { withExtendedLifetime(brokerLock) {} }
    guard try original == Enrollment.load(locations.enrollment) else {
      throw SetupError("Installed apps changed during setup. Try again.")
    }
    let reserve = AppReplacement()
    defer { withExtendedLifetime(reserve) {} }
    for item in items {
      if item.action == .update { try reserve.reserve(item.product, at: item.target) }
      if item.action != .keep {
        let staged = work.appendingPathComponent(item.product.rawValue).appendingPathComponent(item.product.file)
        try reserve.reserve(item.product, at: staged)
      }
      if let old = personalSnapshot?.registeredApp(item.product) {
        try reserve.reserve(item.product, at: old)
      }
    }
    // Pre-17 personal apps do not hold launch leases. Someone may have
    // opened one during unpacking or the earlier service wait.
    try checkPersonalApps(closed: true)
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
        try locations.publish(next, from: work)
      }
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
    try archivePersonalApps()
    return items
  }
}

private extension ProcessInfo {
  var operatingSystemVersionStringForSetup: String {
    let v = operatingSystemVersion
    return "\(v.majorVersion).\(v.minorVersion).\(v.patchVersion)"
  }
}
