import AppKit
import SwiftUI

/// Lives with the manager so that changing sidebar sections does not interrupt setup.
@Observable @MainActor final class ManageApps {
  struct Review: Identifiable {
    let installer: SuiteInstaller
    let installed: SuiteVersion?
    let newLocation: URL?
    var download: DownloadedInstaller?
    var id: Product { installer.product }
    var action: String {
      installed == nil ? "Install" : installed == installer.version ? "Reinstall" : "Update"
    }
  }

  private let locations: InstallLocations
  private let hub: URL
  private let loadUpdates: @MainActor () async throws -> PublishedApps
  private(set) var catalog: AppLibrary?
  private(set) var published = [Product: PublishedApps.Release]()
  let reminders: UpdateReminders
  var offers: [UpdateOffer] {
    UpdateOffer.available(in: catalog?.entries ?? [], published: published)
  }
  // A user action always wins over the background scan, even if it finishes
  // before the network reply comes back. Never lock Apps on an automatic check.
  @ObservationIgnored private var backgroundRunning = false
  @ObservationIgnored private var generation = 0
  private(set) var checking = false {
    didSet { if checking { generation &+= 1 } }
  }
  @ObservationIgnored private var networkAllowed = false
  private(set) var installing: Product? {
    didSet { if installing != nil { generation &+= 1 } }
  }
  private(set) var progress = ""
  private(set) var message: String?
  private(set) var problem = false
  var review: Review?
  @ObservationIgnored private var worker: Task<[InstallItem], Error>?
  @ObservationIgnored private var transfer: Task<Void, Never>?
  @ObservationIgnored private var lastEnrollment: Enrollment?
  @ObservationIgnored private var pendingCheck: Bool?
  var busy: Bool { checking || installing != nil }
  var canCancel: Bool {
    (worker != nil || transfer != nil) && progress != "Finishing installation…"
      && progress != "Canceling…"
  }

  init(
    locations: InstallLocations = .current, hub: URL = Bundle.main.bundleURL,
    defaults: UserDefaults = .standard, loadUpdates: @escaping @MainActor () async throws -> PublishedApps
  ) {
    reminders = UpdateReminders(defaults: defaults)
    self.locations = locations
    self.hub = hub
    self.loadUpdates = loadUpdates
    #if SUITE_DISTRIBUTION
      DownloadedInstaller.cleanHandoffs()
    #endif
  }

  var startWithApps: Bool {
    guard let state = try? Enrollment.load(locations.enrollment) else { return false }
    return state.registeredApp(.hub) != nil
      && !Product.allCases.contains { $0 != .hub && state.registeredApp($0) != nil }
  }

  private var source: URL? {
    let saved = locations.installerFolder
    if let saved, InstallLocations.packageCount(in: saved) > 0 { return saved }
    let nearby = hub.deletingLastPathComponent().appendingPathComponent("Installers")
    return InstallLocations.packageCount(in: nearby) > 0 ? nearby : saved
  }

  @ObservationIgnored private var showingCheck = false
  private func status(_ text: String?, failed: Bool = false) {
    showingCheck = false
    message = text
    problem = failed
  }

  private func read(_ folder: URL?) async throws -> AppLibrary {
    let locations = locations
    let hub = hub
    return try await Task.detached(priority: .userInitiated) {
      try AppLibrary.read(locations: locations, folder: folder, hub: hub)
    }.value
  }

  func refreshIfChanged() {
    guard !busy, review == nil, catalog != nil,
      (try? Enrollment.load(locations.enrollment)) != lastEnrollment
    else { return }
    Task { await refresh() }
  }

  func setNetworkAccess(_ allowed: Bool) {
    if networkAllowed != allowed { generation &+= 1 }
    networkAllowed = allowed
    if !allowed {
      reminders.wentOffline()
      if !published.isEmpty { published = [:] }
    }
  }

  func checkAutomatically() {
    guard !busy, !backgroundRunning, review == nil, reminders.due(online: networkAllowed) else { return }
    Task { await refresh(online: networkAllowed, automatic: true) }
  }

  /// A plain catalog refresh stays local. Scheduled checks never navigate,
  /// replace a manual request or present a failure over the user's work.
  func refresh(online: Bool? = nil, automatic: Bool = false) async {
    guard installing == nil, review == nil else { return }
    if checking {
      if let online, !automatic { pendingCheck = online }
      return
    }
    if automatic {
      guard !backgroundRunning, reminders.due(online: networkAllowed) else { return }
      backgroundRunning = true
    } else {
      checking = true
    }
    let started = generation
    func current() -> Bool {
      !automatic || (reminders.enabled && started == generation && review == nil)
    }
    var failed = false
    defer {
      if let online, current() {
        reminders.checked(online: online && networkAllowed, failed: failed)
      }
      if automatic {
        backgroundRunning = false
      } else {
        checking = false
        if let check = pendingCheck {
          pendingCheck = nil
          Task { await refresh(online: check) }
        }
      }
    }
    do {
      let latest = try await read(source)
      guard current() else { return }
      catalog = latest
      lastEnrollment = latest.enrollment
      guard let online else { return }
      if online {
        do {
          guard networkAllowed else { throw PublishedApps.invalid }
          let latestReleases = try await loadUpdates().available(includingUnsupported: true)
          guard networkAllowed else { throw PublishedApps.invalid }
          guard current() else { return }
          published = latestReleases
        } catch {
          failed = true
          if automatic { return }
          published = [:]
          status(
            "Checked this Mac. Couldn’t reach the suite update list. Try again later.", failed: true
          )
          showingCheck = true
          return
        }
      }
      if automatic {
        if showingCheck { status(nil) }
        return
      }
      defer { showingCheck = true }
      let unavailable = latest.entries.filter {
        guard let installed = $0.installed, let remote = published[$0.product] else { return false }
        return !SuiteInstaller.supported(remote.minimumMacOS) && remote.isNewer(than: installed)
      }
      let updates = latest.entries.filter { row in
        row.installed != nil
          && (row.update
            || (published[row.product]?.isNewer(than: row.installed) == true
              && !unavailable.contains(where: { $0.product == row.product })))
      }.count
      if latest.entries.contains(where: { $0.issue != nil }) {
        status("Some apps need attention. See the details below.", failed: true)
      } else if updates > 0 {
        status(updates == 1 ? "1 update available." : "\(updates) updates available.")
      } else if !unavailable.isEmpty {
        let names = unavailable.map { $0.product.name }.joined(separator: ", ")
        status("A newer version of macOS is needed for updates to " + names + ".")
      } else if online {
        status(
          latest.hasPackages
            ? "No newer versions found in the kit or online."
            : "Your installed apps are up to date.")
      } else {
        status(
          latest.hasPackages
            ? "No updates in this folder. Turn off Offline Mode in Settings to check online."
            : "Choose a kit to check locally, or turn off Offline Mode in Settings to check online."
        )
      }
    } catch {
      failed = true
      if !automatic { status(error.localizedDescription, failed: true) }
    }
  }

  func chooseFolder(for product: Product? = nil) {
    guard !busy else { return }
    let panel = NSOpenPanel()
    panel.title = "Choose the suite installers"
    panel.message =
      "Choose Installers inside the Neural Creative Suite kit, or choose the kit itself."
    panel.prompt = "Use This Folder"
    panel.canChooseDirectories = true
    panel.canChooseFiles = false
    panel.allowsMultipleSelection = false
    panel.directoryURL = catalog?.folder?.deletingLastPathComponent()
    guard panel.runModal() == .OK, let selected = panel.url else { return }
    Task { await select(selected, for: product) }
  }

  func select(_ selected: URL, for product: Product? = nil) async {
    guard !busy else { return }
    checking = true
    defer { checking = false }
    do {
      let folder = try AppLibrary.localDirectory(selected)
      let latest = try await read(folder)
      guard latest.hasPackages else {
        throw SetupError(
          "No compatible installers here. Choose the Installers folder from the Mac suite kit.")
      }
      try locations.rememberInstallers(folder)
      catalog = latest
      lastEnrollment = latest.enrollment
      status(nil)
      if let product {
        guard let row = latest.entries.first(where: { $0.product == product }),
          row.installer != nil
        else {
          throw SetupError("This folder doesn’t contain an installer for \(product.name).")
        }
        if row.installed == nil || row.update { prepare(row) }
      }
    } catch { status(error.localizedDescription, failed: true) }
  }

  func prepare(_ row: LibraryEntry, download: DownloadedInstaller? = nil) {
    guard let installer = row.installer else {
      chooseFolder(for: row.product)
      return
    }
    guard SuiteInstaller.supported(installer.minimum) else {
      status("\(row.product.name) needs macOS \(installer.minimum) or later.", failed: true)
      return
    }
    if row.product != .hub, installer.package.needsNewHubInstaller {
      if let hub = catalog?.entries.first(where: { $0.product == .hub }),
        hub.update, hub.installer?.package.hub == installer.package.hub
      {
        prepare(hub)
      } else {
        status(
          "Choose the complete kit or run Install Neural Hub from this kit first.", failed: true)
      }
      return
    }
    if let current = catalog?.entries.first(where: { $0.product == .hub }),
      row.product != .hub,
      current.needs(installer.hubVersion, hashes: installer.package.hub.binaries)
    {
      status(
        "This editor needs the Hub from the same kit. Update Hub below or open the editor’s installer directly.",
        failed: true)
      return
    }
    guard row.installed == nil || row.update else { return }
    let target = locations.applications.appendingPathComponent(row.product.file)
    let different =
      catalog?.enrollment.registeredApp(row.product).map { $0.path != target.path } ?? false
    review = Review(
      installer: installer, installed: row.installed, newLocation: different ? target : nil,
      download: download)
  }

  func downloadInstaller(_ row: LibraryEntry) {
    guard !busy, review == nil else { return }
    installing = row.product
    progress = "Checking release…"
    status(nil)
    transfer = Task {
      defer {
        installing = nil
        progress = ""
        transfer = nil
      }
      do {
        let available = try await loadUpdates().available(includingUnsupported: true)
        try Task.checkCancellation()
        published = available
        guard let release = available[row.product] else {
          throw SetupError("No Mac installer is available for \(row.product.name) yet.")
        }
        guard SuiteInstaller.supported(release.minimumMacOS) else {
          throw SetupError("\(row.product.name) needs macOS \(release.minimumMacOS) or later.")
        }
        guard release.isNewer(than: row.installed) else {
          status("\(row.product.name) is up to date.")
          return
        }
        if row.product != .hub {
          guard let required = release.hubVersion, let build = release.hubBuild,
            let current = catalog?.entries.first(where: { $0.product == .hub })?.installed
          else { throw PublishedApps.invalid }
          if current < (try SuiteVersion(required, build)) {
            throw SetupError("Update Neural Hub in Apps before downloading \(row.product.name).")
          }
        }
        let download = try await DownloadedInstaller.downloadInstaller(
          release, profile: locations.profile
        ) { text in
          if self.progress != "Canceling…" { self.progress = text }
        }
        try Task.checkCancellation()
        var ready = row
        ready.installer = download.installer
        prepare(ready, download: download)
      } catch is CancellationError { status("Download canceled.") } catch {
        status(error.localizedDescription, failed: true)
      }
    }
  }

  func cancel() {
    guard canCancel else { return }
    progress = "Canceling…"
    worker?.cancel()
    transfer?.cancel()
  }

  func confirm(_ choice: Review) {
    guard !busy else { return }
    review = nil
    let installer = choice.installer
    let product = choice.id
    let locations = locations
    let hub = hub
    installing = product
    progress = "Checking files…"
    status(nil)
    let task = Task.detached(priority: .userInitiated) { [weak self] () throws -> [InstallItem] in
      // The only path that opens another application is an explicit, reviewed
      // Hub update. Editors use the built-in installer without launching code
      // from the installer folder.
      if product == .hub {
        let plan = try installer.verifiedHubPlan(locations: locations)
        let state = try Enrollment.load(locations.enrollment)
        let running = SetupFiles.canonical(hub)?.path
        guard let next = plan.first, next.action != .keep, let running,
          state.registeredApp(.hub)?.path == running,
          next.target.path == (choice.newLocation?.path ?? running)
        else { throw SetupError("This installer can’t replace the running copy of Hub.") }
        try Task.checkCancellation()
        return plan
      }
      let setup = try installer.verifiedSetup(locations: locations)
      return try setup.install(keepingHub: hub) { title in
        Task { @MainActor [weak self] in
          if self?.installing == product && self?.progress != "Canceling…" {
            self?.progress = title
          }
        }
      }
    }
    worker = task
    Task {
      do {
        _ = try await task.value
        worker = nil
        if product == .hub {
          let options = NSWorkspace.OpenConfiguration()
          options.createsNewApplicationInstance = true
          _ = try await NSWorkspace.shared.openApplication(
            at: installer.url, configuration: options)
          choice.download?.keepUntilQuit()
          installing = nil
          NSApp.terminate(nil)
          return
        }
        status("\(product.name) is ready to open.")
      } catch is CancellationError { status("Installation canceled.") } catch {
        status(error.localizedDescription, failed: true)
      }
      worker = nil
      progress = ""
      installing = nil
      await refresh()
    }
  }
}
