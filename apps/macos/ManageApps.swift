import AppKit
import SwiftUI

/// Lives with the manager so that changing sidebar sections does not interrupt setup.
@Observable @MainActor final class ManageApps {
  struct Review: Identifiable {
    let installer: SuiteInstaller
    let installed: SuiteVersion?
    let newLocation: URL?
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
  private(set) var checking = false
  private(set) var installing: Product?
  private(set) var progress = ""
  private(set) var message: String?
  private(set) var problem = false
  var review: Review?
  @ObservationIgnored private var worker: Task<[InstallItem], Error>?
  @ObservationIgnored private var lastEnrollment: Enrollment?
  @ObservationIgnored private var pendingCheck: Bool?
  var busy: Bool { checking || installing != nil }
  var canCancel: Bool {
    worker != nil && progress != "Finishing installation…" && progress != "Canceling…"
  }

  init(
    locations: InstallLocations = .current, hub: URL = Bundle.main.bundleURL,
    loadUpdates: @escaping @MainActor () async throws -> PublishedApps
  ) {
    self.locations = locations
    self.hub = hub
    self.loadUpdates = loadUpdates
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

  private func status(_ text: String?, failed: Bool = false) {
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

  /// Opening Apps and returning to the window only inspect local files.
  /// Only Check for Updates requests a published list, and only when online.
  func refresh(online: Bool? = nil) async {
    guard installing == nil, review == nil else { return }
    if checking {
      if let online { pendingCheck = online }
      return
    }
    checking = true
    defer {
      checking = false
      if let check = pendingCheck {
        pendingCheck = nil
        Task { await refresh(online: check) }
      }
    }
    do {
      let latest = try await read(source)
      catalog = latest
      lastEnrollment = latest.enrollment
      guard let online else { return }
      published = [:]
      if online {
        do { published = try await loadUpdates().available() } catch {
          status(
            "Checked this Mac. Couldn’t reach the suite update list. Try again later.", failed: true
          )
          return
        }
      }
      let updates = latest.entries.filter {
        $0.installed != nil
          && ($0.update || published[$0.product]?.isNewer(than: $0.installed) == true)
      }.count
      if latest.entries.contains(where: { $0.issue != nil }) {
        status("Some apps need attention. See the details below.", failed: true)
      } else if updates > 0 {
        status(updates == 1 ? "1 update available." : "\(updates) updates available.")
      } else if online {
        status(
          latest.hasPackages
            ? "No newer versions found in the kit or online." : "No compatible updates published.")
      } else {
        status(
          latest.hasPackages
            ? "No updates in this folder. Turn off Offline Mode in Settings to check online."
            : "Choose a kit to check locally, or turn off Offline Mode in Settings to check online."
        )
      }
    } catch { status(error.localizedDescription, failed: true) }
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

  func prepare(_ row: LibraryEntry) {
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
        status("Choose the complete kit or run Install Neural Hub from this kit first.", failed: true)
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
      installer: installer, installed: row.installed, newLocation: different ? target : nil)
  }

  func cancel() {
    guard canCancel else { return }
    progress = "Canceling…"
    worker?.cancel()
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
