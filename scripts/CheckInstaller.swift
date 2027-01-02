import Foundation

// Compile with only the installation engine. Every Applications folder and
// enrollment lives in this temporary directory. No editor or user DB is opened.
@main
struct CheckInstaller {
  static func require(_ value: Bool, _ message: String) throws {
    if !value { throw SetupError(message) }
  }

  static func mustFail(_ message: String, _ test: () throws -> Void) throws {
    do { try test() } catch { return }
    throw SetupError(message)
  }

  static func main() async {
    do {
      guard CommandLine.arguments.count == 2 else {
        throw SetupError("Pass the installers directory.")
      }
      // Use the same path as setup, even when Foundation shortens /private/tmp to /tmp.
      guard let folder = SetupFiles.canonical(URL(fileURLWithPath: CommandLine.arguments[1])) else {
        throw SetupError("Cannot resolve the installers directory.")
      }
      try await run(folder)
    } catch {
      FileHandle.standardError.write(
        Data("Installation check failed — \(error.localizedDescription)\n".utf8))
      exit(1)
    }
  }

  static func run(_ folder: URL) async throws {
    let fm = FileManager.default
    guard let temporary = SetupFiles.canonical(fm.temporaryDirectory) else {
      throw SetupError("Missing temporary directory")
    }
    let root =
      temporary
      .appendingPathComponent("Neural Installer " + UUID().uuidString)
    try fm.createDirectory(
      at: root, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
    defer { try? fm.removeItem(at: root) }
    func location(_ name: String) -> InstallLocations {
      let base = root.appendingPathComponent(name)
      return InstallLocations(
        applications: base.appendingPathComponent("Applications/Neural Creative Suite"),
        profile: base.appendingPathComponent("Library/Application Support/NeuralHub"),
        otherHubFolders: [])
    }
    func resources(_ product: Product) -> URL {
      folder.appendingPathComponent("Install " + product.file).appendingPathComponent(
        "Contents/Resources")
    }
    let available = Product.allCases.filter { fm.fileExists(atPath: resources($0).path) }
    try require(available.first == .hub, "Missing standalone installer")
    for product in available {
      try SetupFiles.verify(
        resources(product).deletingLastPathComponent().deletingLastPathComponent(),
        identifier: product.installerIdentifier)
    }
    let standalone = try Installation(resources: resources(.hub), locations: location("Standalone"))
    let standalonePlan = try standalone.plan()
    try require(standalonePlan.count == 1 && standalonePlan[0].action == .add, "Standalone plan")
    try require(
      !fm.fileExists(atPath: standalone.locations.profile.path),
      "Checking the installation plan changed the profile")
    let first = try await Task.detached {
      try standalone.install { message in
        if message == "Finishing installation…" { withUnsafeCurrentTask { $0?.cancel() } }
      }
    }.value
    try require(try standalone.plan().allSatisfy { $0.action == .keep }, "Hub should be reused")
    try require(
      try Enrollment.load(standalone.locations.enrollment).builds.count == 3, "Missing identities")
    print("Standalone Hub installed with broker, manager and help runtime registrations")

    if let previous = ProcessInfo.processInfo.environment["NEURAL_HUB_PRE_HELP_APP"] {
      let paths = location("Upgrade")
      try paths.check(paths.profile, create: true)
      try paths.check(paths.applications, create: true)
      let old = paths.applications.appendingPathComponent(Product.hub.file)
      try fm.copyItem(at: URL(fileURLWithPath: previous), to: old)
      let identity = try AppIdentity(old, product: .hub, destination: old, sdk: "0.2.0")
      try require(identity.entries.count == 2, "Supply a Hub from before shared help")
      let installer = try Installation(resources: resources(.hub), locations: paths)
      try mustFail("Unregistered legacy Hub should stay untouched") { _ = try installer.plan() }
      var registry = Enrollment()
      try registry.register(identity.entries)
      try JSONEncoder().encode(registry).write(to: paths.enrollment, options: .atomic)
      try require(try installer.plan().first?.action == .update, "Old Hub should upgrade")
      _ = try installer.install()
      let updated = try Enrollment.load(paths.enrollment)
      try require(
        updated.builds.count == 3 && updated.builds.contains { $0.role == "help-runtime" },
        "Upgrading Hub must register the helper")
      print("Upgraded registered pre-help Hub build \(identity.build) with two identities")
    }

    #if SUITE_DISTRIBUTION
      let receipt = standalone.locations.enrollment
      let bytes = try Data(contentsOf: receipt)
      var altered = try Enrollment.load(receipt)
      altered.builds[0].proof = String(repeating: "0", count: 128)
      try JSONEncoder().encode(altered).write(to: receipt, options: .atomic)
      try mustFail("Accepted a forged role signature") { _ = try standalone.plan() }
      try bytes.write(to: receipt, options: .atomic)
      print("The stable registration rejected a changed signature")
    #endif

    let home = standalone.locations
    if Product.hub.binaries["help-runtime"] == nil {
      // Only the newer standalone setup can enroll a new executable. This
      // manager can review the known transition without gaining write access.
      let next = root.appendingPathComponent("Upgrade metadata")
      try fm.createDirectory(at: next, withIntermediateDirectories: true)
      let metadata = next.appendingPathComponent("Package.json")
      let hub = standalone.package.hub
      func writeManifest(_ build: String, _ role: String) throws {
        var binaries = hub.binaries
        binaries[role] = String(repeating: "a", count: 64)
        let record: [String: Any] = [
          "product": "hub", "version": "0.2.0", "build": build, "binaries": binaries,
          "archiveSHA256": hub.archiveSHA256,
        ]
        let manifest: [String: Any] = [
          "format": 1, "channel": "development", "hubProtocol": "1.0", "hub": record,
        ]
        try JSONSerialization.data(withJSONObject: manifest).write(to: metadata)
      }
      try writeManifest("9", "help-runtime")
      let candidate = try Package.read(next, listing: true)
      let plan = try Installation.hubUpdatePlan(
        resources: next, locations: home, expected: candidate)
      try require(
        candidate.needsNewHubInstaller && plan.first?.action == .update,
        "Missing update for the kit with a model runtime")
      try mustFail("Old setup can install unrecognized Hub components") {
        _ = try Installation(resources: next, locations: home)
      }
      for (build, role) in [("8", "help-runtime"), ("9", "unexpected")] {
        try writeManifest(build, role)
        try mustFail("Unsupported or incomplete upgrade offered in Apps") {
          _ = try Package.read(next, listing: true)
        }
      }
      print("Only the newer Hub installer can apply the shared help upgrade")
    }
    try home.rememberInstallers(folder, automatic: true)
    try require(
      home.installerFolder?.path == SetupFiles.canonical(folder)?.path, "Lost installer folder")
    let library = try AppLibrary.read(
      locations: home, folder: home.installerFolder, hub: first[0].target)
    try require(
      library.entries.count == 5
        && library.entries.allSatisfy { row in
          row.issue == nil && (row.installed != nil) == (row.product == .hub)
            && (row.installer != nil) == available.contains(row.product) && !row.update
        }, "Apps must show Hub, installed editors and absent editors separately")
    var rebuilt = library.entries[0]
    rebuilt.installedHashes["manager"] = String(repeating: "0", count: 64)
    try require(rebuilt.rebuild, "An updated executable with the same build number was missed")
    let moved = root.appendingPathComponent("AppTranslocation")
    try fm.createDirectory(at: moved, withIntermediateDirectories: true)
    try mustFail("A temporary Gatekeeper location was saved") {
      try home.rememberInstallers(moved)
    }
    let current = try SuiteVersion("4.2.0", "9")
    let newer = try SuiteVersion("4.2.0", "10")
    try require(
      newer > current && newer < (try SuiteVersion("4.10.0", "1")), "Numeric version ordering")
    let dummy = String(repeating: "a", count: 64)
    let index = """
      {"format":1,"hubProtocol":"1.0","releases":[
        {"product":"audacity","version":"4.2.0","build":"10","minimumMacOS":"14.0",
         "architecture":"arm64","hubVersion":"0.2.0","hubBuild":"10","bytes":123,"sha256":"\(dummy)","proof":"\(dummy + dummy)","tag":"v0.2.0"},
        {"product":"ovp","version":"1.0","build":"1","minimumMacOS":"999.0",
         "architecture":"arm64","hubVersion":"0.2.0","hubBuild":"10","bytes":123,"sha256":"\(dummy)","proof":"\(dummy + dummy)","tag":"v0.2.0"}
      ]}
      """
    #if arch(arm64)
      let updates = try JSONDecoder().decode(PublishedApps.self, from: Data(index.utf8)).available()
      try require(
        updates.count == 1 && updates[.audacity]?.isNewer(than: current) == true
          && updates[.audacity]?.isNewer(than: newer) == false
          && updates[.audacity]?.page.absoluteString
            == "https://github.com/TheMarco/NeuralCreativeSuite/releases/tag/v0.2.0",
        "Check for Updates selected an incompatible or older build")
    #endif
    try mustFail("The update list accepted an external destination") {
      let malformed = index.replacingOccurrences(of: "v0.2.0", with: "https://example.com")
      _ = try JSONDecoder().decode(PublishedApps.self, from: Data(malformed.utf8)).available()
    }
    print("Apps found the local installers and filtered published updates")

    // Simulate a force quit after moving the previous Hub out, before publishing
    // its replacement. Setup must restore that exact app before inspecting it.
    let original = try Enrollment.load(standalone.locations.enrollment)
    let oldHub = first[0].target
    let oldID = try InstallTransaction.fileID(oldHub)
    let work = standalone.locations.applications.appendingPathComponent(
      ".setup-" + UUID().uuidString)
    try fm.createDirectory(
      at: work, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
    let change = InstallTransaction.Change(product: .hub, old: oldID, staged: 0)
    try InstallTransaction(previous: original, next: original, changes: [change]).save(work)
    try fm.moveItem(at: oldHub, to: work.appendingPathComponent("previous-" + Product.hub.file))
    try require(try standalone.needsRecovery(), "Interrupted install was missed")
    _ = try standalone.install()
    try require(
      try InstallTransaction.fileID(oldHub) == oldID && !standalone.needsRecovery(),
      "Previous Hub was lost after interruption")

    let lock = try FileHandle(
      forUpdating: standalone.locations.profile.appendingPathComponent("setup.lock"))
    try require(
      flock(lock.fileDescriptor, LOCK_EX | LOCK_NB) == 0, "Couldn't reserve the setup lock")
    try mustFail("A second installer ran concurrently") { _ = try standalone.install() }
    try lock.close()
    print("Interrupted update recovered and concurrent installation blocked")

    // Simulate a service doing work. Setup may request shutdown but it cannot
    // take the service lock, and a failed or cancelled attempt must leave no
    // live request. Simulate the old service releasing the lock on its own.
    let owner = try FileHandle(forUpdating: home.profile.appendingPathComponent("owner.lock"))
    try require(flock(owner.fileDescriptor, LOCK_EX | LOCK_NB) == 0, "Service still running")
    try mustFail("Setup interrupted a busy service") {
      _ = try ServicePause(home, legacy: false, progress: { _ in }, waitLimit: 0.05)
    }
    let request = try FileHandle(forUpdating: home.profile.appendingPathComponent(".neural-update.lock"))
    try require(flock(request.fileDescriptor, LOCK_EX | LOCK_NB) == 0, "Left a stale update request")
    try require(flock(request.fileDescriptor, LOCK_UN) == 0, "Release request")
    var sawRequest = false
    let missing = home.applications.appendingPathComponent("Missing.app")
    let legacy = ServicePause.requiresLegacyWait([missing], shared: false)
    try require(legacy, "Lost the idle wait when a legacy app was moved")
    let pause = try ServicePause(home, legacy: legacy, progress: { message in
      sawRequest = message.contains("automatically") &&
        flock(request.fileDescriptor, LOCK_EX | LOCK_NB) != 0 && errno == EWOULDBLOCK
      _ = flock(owner.fileDescriptor, LOCK_UN)
    }, waitLimit: 1.0)
    try withExtendedLifetime(pause) {
      try require(sawRequest, "Setup did not request idle shutdown")
      try require(flock(owner.fileDescriptor, LOCK_EX | LOCK_NB) != 0, "Service could restart mid-install")
    }
    try request.close()
    try owner.close()
    print("Setup respected a busy service, cleared its request and continued after idle shutdown")

    #if SUITE_DISTRIBUTION
      // Simulate the inherited download metadata of a Finder-expanded ZIP.
      // Only the temporary copy is marked. The original installer must keep
      // its quarantine and the assessed app must launch at the approved path.
      let fromWeb = root.appendingPathComponent("Web/Install Neural Hub.app")
      try fm.createDirectory(at: fromWeb.deletingLastPathComponent(), withIntermediateDirectories: true)
      try fm.copyItem(at: resources(.hub).deletingLastPathComponent().deletingLastPathComponent(),
                      to: fromWeb)
      let webResources = fromWeb.appendingPathComponent("Contents/Resources")
      let zip = webResources.appendingPathComponent("hub.zip")
      let attr = "com.apple.quarantine"
      let mark = "0083;69560000;Safari;" + UUID().uuidString
      for item in [fromWeb, zip] {
        try require(setxattr(item.path, attr, mark, mark.utf8.count, 0, 0) == 0,
                    "Couldn’t simulate a downloaded installer")
      }
      try SetupFiles.verify(fromWeb, identifier: Product.hub.installerIdentifier)
      let webSetup = try Installation(resources: webResources, locations: location("Downloaded"))
      let web = try webSetup.install()
      try require(getxattr(zip.path, attr, nil, 0, 0, 0) > 0 &&
                  getxattr(fromWeb.path, attr, nil, 0, 0, 0) > 0 &&
                  getxattr(web[0].target.path, attr, nil, 0, 0, 0) < 0 && errno == ENOATTR,
                  "The installed Hub inherited the outer download’s temporary launch metadata")
      print("Downloaded installer retained its quarantine and Gatekeeper approved the staged Hub")

      let local = location("MovePersonal")
      let global = root.appendingPathComponent("Machine/Applications")
      try fm.createDirectory(at: global, withIntermediateDirectories: true)
      let machine = InstallLocations(
        applications: global.appendingPathComponent("Neural Creative Suite"), profile: local.profile,
        otherHubFolders: [], shared: true)
      let fresh = try Installation(resources: resources(.hub), locations: machine)
      let prior = try Installation(resources: resources(available.last!), locations: local)
      _ = try prior.install()
      let sentinel = local.profile.appendingPathComponent("keep-me.txt")
      try Data("private".utf8).write(to: sentinel)
      let oldState = try Enrollment.load(local.enrollment)
      if available.count > 1 {
        try mustFail("Partial move would break an installed editor") {
          _ = try fresh.movingPersonalApps(using: root)
        }
        let missing = local.applications.appendingPathComponent(available.last!.file)
        let trash = root.appendingPathComponent("Removed \(available.last!.file)")
        try fm.moveItem(at: missing, to: trash)
        let remaining = try fresh.movingPersonalApps(using: root)
        try require(try remaining.plan().map(\.product) == [.hub],
                    "A removed editor blocked migration or would be reinstalled")
        try fm.moveItem(at: trash, to: missing)
      }
      let personalPlan = try fresh.movingPersonalApps(using: folder)
      try require(personalPlan.migrating, "Missing migration")
      let surprise = local.applications.appendingPathComponent("family.movie")
      try Data("unrelated".utf8).write(to: surprise)
      try mustFail("Moving a folder with unrelated files") { _ = try personalPlan.install() }
      try require(try Enrollment.load(local.enrollment) == oldState && fm.fileExists(atPath: surprise.path),
                  "Preparation modified the personal installation")
      try fm.removeItem(at: surprise)
      let oldManager = local.applications.appendingPathComponent(Product.hub.file)
      let active = try FileHandle(forReadingFrom: oldManager.appendingPathComponent("Contents/MacOS/neural-manager"))
      try require(flock(active.fileDescriptor, LOCK_SH | LOCK_NB) == 0, "Lock the editor in another login")
      try mustFail("Replaced a running app in another login session") {
        try AppReplacement().reserve(.hub, at: oldManager)
      }
      try active.close()
      let migrated = try await Task.detached {
        try personalPlan.install { message in
          if message == "Finishing installation…" { withUnsafeCurrentTask { $0?.cancel() } }
        }
      }.value
      let published = try Enrollment.load(machine.enrollment)
      try require(Set(published.builds.map(\.role)) == Set(oldState.builds.map(\.role)) &&
        migrated.allSatisfy { $0.target.deletingLastPathComponent().path == machine.applications.path },
        "Migration lost a registered app")
      try require(try Data(contentsOf: sentinel) == Data("private".utf8) &&
        !fm.fileExists(atPath: local.applications.path) && !fm.fileExists(atPath: local.enrollment.path),
        "Settings moved or stale registration remains")
      let backups = try fm.contentsOfDirectory(atPath: local.profile.path).filter { $0.hasSuffix(".noindex") }
      try require(backups.count == 1 && fm.fileExists(atPath:
        local.profile.appendingPathComponent(backups[0]).appendingPathComponent(Product.hub.file).path),
        "The previous installation was not preserved")
      for path in [machine.enrollment, machine.applications.appendingPathComponent(".neural-service.lock")] {
        var info = stat()
        try require(lstat(path.path, &info) == 0 && info.st_mode & 0o777 == 0o644,
                    "Missing read-only access for other accounts")
      }
      let second = InstallLocations(applications: machine.applications, profile: location("Second").profile,
                                    otherHubFolders: [], shared: true)
      try require(try Enrollment.load(second.enrollment) == published && !fm.fileExists(atPath: second.profile.path),
                  "Sharing app identities created or shared profile data")
      try require(try fresh.plan().allSatisfy { $0.action == .keep }, "Unexpected shared reinstallation")
      for app in migrated {
        let held = try FileHandle(forReadingFrom: app.target.appendingPathComponent("Contents/MacOS/" + app.product.executable))
        try require(flock(held.fileDescriptor, LOCK_SH | LOCK_NB) == 0, "Launch lease leaked after install")
        try held.close()
      }
      print("Personal install migrated with a backup, isolated profile and shared signed identities")
    #endif

    guard let editor = available.dropFirst().first else { return }
    let downloads = root.appendingPathComponent("Downloads")
    try fm.createDirectory(at: downloads, withIntermediateDirectories: true)
    let single = downloads.appendingPathComponent("Install " + Product.hub.file)
    try fm.copyItem(
      at: resources(.hub).deletingLastPathComponent().deletingLastPathComponent(), to: single)
    try home.rememberInstallers(downloads, automatic: true)
    try require(
      home.installerFolder?.path == SetupFiles.canonical(folder)?.path,
      "Opening a single installer displaced a complete kit")
    try home.rememberInstallers(downloads)
    try require(
      home.installerFolder?.path == downloads.path, "An explicit change of source was ignored")
    // A cancelled or damaged editor installer cannot install a partial pair.
    let cancelled = try Installation(
      resources: resources(editor), locations: location("Cancellation"))
    let task = Task<Void, Error> {
      _ = try cancelled.install { message in
        if message.contains(editor.name) { withUnsafeCurrentTask { $0?.cancel() } }
      }
    }
    do {
      try await task.value
      throw SetupError("Cancellation should stop installation")
    } catch is CancellationError {}
    try require(
      !fm.fileExists(atPath: cancelled.locations.enrollment.path)
        && (try fm.contentsOfDirectory(atPath: cancelled.locations.applications.path)).isEmpty,
      "Cancellation left an installed application")
    let damaged = root.appendingPathComponent("Damaged")
    try fm.createDirectory(at: damaged, withIntermediateDirectories: false)
    try fm.copyItem(
      at: resources(editor).appendingPathComponent("Package.json"),
      to: damaged.appendingPathComponent("Package.json"))
    try Data("damaged".utf8).write(to: damaged.appendingPathComponent("hub.zip"))
    let bad = try Installation(resources: damaged, locations: location("Damaged setup"))
    try mustFail("A corrupt Hub was accepted") { _ = try bad.install() }
    try require(
      !fm.fileExists(atPath: bad.locations.enrollment.path)
        && (try fm.contentsOfDirectory(atPath: bad.locations.applications.path)).isEmpty,
      "Bad Hub left files installed")
    print("Cancellation and damaged Hub both blocked editor installation")

    let rollback = try Installation(resources: resources(editor), locations: location("Rollback"))
    let collision = rollback.locations.applications.appendingPathComponent(editor.file)
    try mustFail("Concurrent change should block commit") {
      _ = try rollback.install { message in
        if message == "Finishing installation…" {
          _ = fm.createFile(atPath: collision.path, contents: Data("untouched".utf8))
        }
      }
    }
    try require(try Data(contentsOf: collision) == Data("untouched".utf8), "Removed unrelated file")
    try require(
      !fm.fileExists(
        atPath: rollback.locations.applications.appendingPathComponent(Product.hub.file).path)
        && !fm.fileExists(atPath: rollback.locations.enrollment.path), "Rollback failed")
    try mustFail("Unrecognized app was accepted") { _ = try rollback.plan() }
    print("Rollback left a concurrent file untouched and removed the staged Hub")

    let shared = location("Shared")
    var roles = Set(["broker", "manager", "help-runtime"])
    var originalHubID: UInt64?
    for product in available.dropFirst() {
      // The first editor in the shared sequence already installs into an empty
      // profile. Repeat that exercise for each of the other entry points.
      if originalHubID != nil {
        let empty = location("First " + product.rawValue)
        let fresh = try Installation(resources: resources(product), locations: empty)
        let newPlan = try fresh.plan()
        try require(
          newPlan.map(\.product) == [.hub, product] && newPlan.allSatisfy { $0.action == .add },
          "\(product.name) must include Hub on first install")
        _ = try fresh.install()
        let registered = try Enrollment.load(empty.enrollment)
        let expected = Set(Product.hub.binaries.keys).union(product.binaries.keys)
        try require(
          Set(registered.builds.map(\.role)) == expected
            && (try fresh.plan()).allSatisfy { $0.action == .keep },
          "\(product.name) first installation didn't register both apps")
        print("\(product.name) installed first with its own copy of Hub in an empty profile")
      }
      guard let offer = library.entries.first(where: { $0.product == product })?.installer else {
        throw SetupError("The Apps list missed \(product.name).")
      }
      let setup = try offer.verifiedSetup(locations: shared)
      try require(
        setup.package.hub.archiveSHA256 == standalone.package.hub.archiveSHA256,
        "Different bundled Hub archive")
      let plan = try setup.plan()
      try require(
        plan.count == 2 && plan[0].product == .hub && plan[1].product == product
          && plan[0].action == (originalHubID == nil ? .add : .keep) && plan[1].action == .add,
        "Wrong plan")
      if originalHubID == nil {
        try mustFail("The running manager was allowed to replace itself") {
          _ = try setup.install(keepingHub: first[0].target)
        }
      }
      let items = try setup.install(keepingHub: originalHubID == nil ? nil : plan[0].target)
      let hubID =
        try fm.attributesOfItem(atPath: items[0].target.path)[.systemFileNumber] as? UInt64
      try require(hubID != nil && (originalHubID == nil || originalHubID == hubID), "Hub replaced")
      originalHubID = hubID
      roles.insert(product.rawValue)
      let enrollment = try Enrollment.load(shared.enrollment)
      try require(Set(enrollment.builds.map(\.role)) == roles, "Lost existing editor registration")
      for build in enrollment.builds {
        try require(
          try SetupFiles.digest(URL(fileURLWithPath: build.path)) == build.sha256, "Wrong digest")
      }
      try require(try setup.plan().allSatisfy { $0.action == .keep }, "Repeat install should reuse")
      print("\(product.name) · \(roles.count) active registrations · shared Hub verified")
    }
    let refreshed = try AppLibrary.read(
      locations: shared, folder: folder,
      hub: shared.applications.appendingPathComponent(Product.hub.file))
    try require(
      refreshed.entries.allSatisfy {
        ($0.installed != nil) == available.contains($0.product) && !$0.update && $0.issue == nil
      }, "Apps did not reflect the completed installs")
    print("Apps recognized the installed versions and offered no redundant update")
    #if SUITE_DISTRIBUTION
      // Run both sides under a disposable Mac home. Keep the real user profile,
      // credentials, open editor windows and projects out of this check.
      let isolated = root.appendingPathComponent("Shared")
      let mac = shared.applications.appendingPathComponent("Neural Hub.app/Contents/MacOS")
      let environment = [
        "PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "HOME": isolated.path,
        "CFFIXED_USER_HOME": isolated.path, "TMPDIR": isolated.path + "/",
      ]
      let broker = Process()
      broker.executableURL = mac.appendingPathComponent("neural-hubd")
      broker.environment = environment
      try broker.run()
      defer {
        if broker.isRunning { broker.terminate() }
        broker.waitUntilExit()
      }
      for _ in 0..<100 {
        if fm.fileExists(atPath: shared.profile.appendingPathComponent("owner.lock").path) { break }
        if !broker.isRunning {
          throw SetupError("Couldn’t start the installed broker in the isolated profile.")
        }
        try await Task.sleep(nanoseconds: 50_000_000)
      }
      let check = Process()
      check.executableURL = mac.appendingPathComponent("neural-manager")
      check.environment = environment
      check.arguments = ["--verify-installation"]
      try check.run()
      check.waitUntilExit()
      try require(
        check.terminationStatus == 0 && broker.isRunning,
        "Signed manager could not verify the installed broker and editors")
      print("Authenticated the installed manager and broker in a temporary Mac account folder")
      if (Int(standalone.package.hub.build) ?? 0) >= 17 {
        let started = ProcessInfo.processInfo.systemUptime
        let update = try ServicePause(shared, legacy: false, progress: { _ in })
        for _ in 0..<50 where broker.isRunning {
          try await Task.sleep(nanoseconds: 40_000_000)
        }
        try withExtendedLifetime(update) {
          try require(!broker.isRunning && broker.terminationReason == .exit &&
            broker.terminationStatus == 0, "Service did not exit cleanly")
        }
        print("Signed idle service closed for setup in \(Int((ProcessInfo.processInfo.systemUptime - started) * 1000)) ms")
      }
    #endif
    let external = location("Reuse")
    let reuse = InstallLocations(
      applications: external.applications, profile: external.profile,
      otherHubFolders: [first[0].target.deletingLastPathComponent()])
    let existing = try Installation(resources: resources(editor), locations: reuse)
    let existingPlan = try existing.plan()
    try require(
      existingPlan.first?.action == .keep
        && existingPlan.first?.target.path == first[0].target.path,
      "Compatible existing Hub was not detected")
    print("Existing compatible Hub detected outside the editor folder")
    let alternate = InstallLocations(
      applications: location("Alternate").applications,
      profile: shared.profile, otherHubFolders: [])
    let registered = try Installation(resources: resources(editor), locations: alternate)
    let registeredPlan = try registered.plan()
    try require(
      registeredPlan.count == 2
        && registeredPlan.allSatisfy {
          $0.action == .keep
            && $0.target.deletingLastPathComponent().path == shared.applications.path
        }, "Setup displaced a registered app outside its managed directory")
    print("Verified registered apps take precedence over duplicate installations")
  }
}
