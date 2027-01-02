import AppKit
import SwiftUI
import UniformTypeIdentifiers

private final class AppDelegate: NSObject, NSApplicationDelegate {
  weak var apps: ManageApps?
  func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
    apps?.installing == nil ? .terminateNow : .terminateCancel
  }
  func applicationWillFinishLaunching(_ notification: Notification) {
    let this = NSRunningApplication.current
    if let bundle = this.bundleIdentifier,
      let active = NSRunningApplication.runningApplications(withBundleIdentifier: bundle).first(
        where: {
          $0 != this && $0.executableURL == this.executableURL
            && $0.processIdentifier < this.processIdentifier
        })
    {
      active.activate(options: [.activateAllWindows])
      NSApp.terminate(nil)
    }
  }
  func applicationDidFinishLaunching(_ notification: Notification) {
    NSApp.setActivationPolicy(.regular)
    NSApp.activate(ignoringOtherApps: true)
  }
  func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}
@main enum HubEntry {
  @MainActor static func main() {
    if CommandLine.arguments == [CommandLine.arguments[0], "--verify-installation"] {
      Task {
        do { try await checkInstallation() } catch {
          FileHandle.standardError.write(Data(("Installation check failed. " + error.localizedDescription + "\n").utf8))
          exit(1)
        }
        exit(0)
      }
      dispatchMain()
    }
    NeuralHubApp.main()
  }

  // For troubleshooting, use the installed manager and the normal peer
  // handshake. Never open a document, contact a provider, or log account data.
  @MainActor private static func checkInstallation() async throws {
    struct Diagnostics: Decodable { let domain: String }
    struct Located: Decodable { let binary: String }
    let locations = InstallLocations.current
    let state = try Enrollment.load(locations.enrollment)
    guard let hub = state.registeredApp(.hub),
      hub.path == SetupFiles.canonical(Bundle.main.bundleURL)?.path
    else { throw SetupError("Run the installed copy of Neural Hub.") }
    let client = Broker()
    let diagnostics: Diagnostics = try await client.call("diagnostics.export")
    guard diagnostics.domain == SetupChannel.domain else { throw SetupError("Unexpected Hub profile.") }
    for product in Product.allCases {
      guard let app = state.registeredApp(product) else { continue }
      let identity = try AppIdentity(app, product: product, destination: app, sdk: "")
      guard state.contains(identity.entries) else { throw SetupError("An installed app changed.") }
      if product != .hub {
        let located: Located = try await client.call("editors.locate", ["editor": product.rawValue])
        guard located.binary == identity.entries.first?.path else { throw SetupError("Unexpected editor path.") }
      }
      print("\(product.name) \(identity.version) verified")
    }
    print("Authenticated \(diagnostics.domain) broker and \(state.builds.count) registered executables.")
  }
}

struct NeuralHubApp: App {
  @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate
  @State private var model = Model()
  @AppStorage("studioAppearance") private var appearance = "Dark"
  var body: some Scene {
    Window("Neural Hub", id: "manager") {
      RootView(model: model).frame(minWidth: 850, minHeight: 570)
        .onAppear { delegate.apps = model.apps }
        .preferredColorScheme(
          appearance == "System" ? nil : (appearance == "Light" ? .light : .dark))
    }
    .defaultSize(width: 1040, height: 700)
    .windowStyle(.hiddenTitleBar)
    .windowResizability(.contentMinSize)
    .commands {
      CommandGroup(after: .appInfo) {
        Button("Check for Updates…") { model.checkForUpdates() }
          .disabled(model.apps.busy || model.modalPresented)
      }
      CommandGroup(replacing: .newItem) {
        Button("Add MCP Server…") { model.addServer() }.keyboardShortcut("n")
          .disabled(!model.canAdd)
        Button("Refresh") {
          Task {
            if model.page == .apps { await model.apps.refresh() } else { await model.refresh() }
          }
        }.keyboardShortcut("r")
      }
      CommandGroup(replacing: .help) {
        Button("Getting Started with Neural Hub") { model.showHelp = true }
          .keyboardShortcut("?", modifiers: [.command]).disabled(model.modalPresented)
        if let guide = Bundle.main.url(
          forResource: "index", withExtension: "html", subdirectory: "SuiteGuides/guides/hub")
          ?? Bundle.main.url(forResource: "NeuralHubHelp", withExtension: "html")
        {
          Button("Neural Hub Help") { NSWorkspace.shared.open(guide) }
        }
      }
      CommandMenu("Go") {
        ForEach(Array(Page.allCases.enumerated()), id: \.element.id) { i, page in
          Button(page.rawValue) { model.go(page) }.keyboardShortcut(
            KeyEquivalent(Character(String(i + 1))))
            .disabled(model.modalPresented)
        }
      }
    }
  }
}
struct RootView: View {
  @Bindable var model: Model
  var body: some View {
    VStack(spacing: 0) {
      topBar
      Rectangle().fill(StudioTheme.border).frame(height: 1)
      HStack(spacing: 0) {
        StudioSidebar(model: model)
        Rectangle().fill(StudioTheme.border).frame(width: 1)
        VStack(spacing: 0) {
          if let error = model.error {
            HStack {
              Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
              Text(error).textSelection(.enabled)
              Spacer()
              Button("Dismiss") { model.error = nil }.buttonStyle(.borderless)
            }.padding(12).background(.orange.opacity(0.1))
          }
          UpdateBanner(model: model)
          switch model.page {
          case .apps: SuiteApps(model: model, apps: model.apps)
          case .discover: Discover(model: model)
          case .connections: Connections(model: model)
          case .activity: Activity(model: model)
          case .settings: SettingsView(model: model)
          case .localHelp: HelpModelView(model:model)
          }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background(StudioTheme.canvas)
      }
    }
    .ignoresSafeArea(.container, edges: .top)
    .navigationTitle("Neural Hub · " + model.page.rawValue)
    .task {
      while !Task.isCancelled {
        await model.refresh()
        if model.connected && !model.modalPresented && !model.submitting {
          model.apps.checkAutomatically()
        }
        try? await Task.sleep(for: .seconds(2))
      }
    }
    .sheet(item: $model.disclosure) { s in Consent(model: model, submission: s) }
    .sheet(item: $model.serverSheet) { route in ServerSetup(model: model, route: route) }
    .sheet(isPresented: $model.showHelp) { HubGuide(model: model) }
    .sheet(item: $model.installerReview) { review in
      AppReview(review: review, model: model)
    }
    .onChange(of: model.apps.installing) { _, product in
      NSApp.mainWindow?.standardWindowButton(.closeButton)?.isEnabled = product == nil
    }
    .tint(StudioTheme.accent)
  }

  private var topBar: some View {
    HStack(spacing: 12) {
      HStack(spacing: 6) {
        Image(nsImage: NSApp.applicationIconImage).resizable().interpolation(.high)
          .frame(width: 22, height: 22).accessibilityHidden(true)
        Text("Neural Hub").font(.system(size: 13, weight: .semibold))
      }.padding(.leading, 81).frame(width: 196, alignment: .leading)
      Divider().frame(height: 21)
      Text(model.page.rawValue).font(.system(size: 13, weight: .semibold))
      Spacer()
      Button {
        model.showHelp = true
      } label: {
        Image(systemName: "questionmark.circle").font(.system(size: 15))
          .frame(width: 26, height: 28).contentShape(Rectangle())
      }.buttonStyle(.plain).accessibilityLabel("Getting started").help("Getting started")
      if model.page == .apps {
        Button {
          model.checkForUpdates()
        } label: {
          Label("Check for Updates", systemImage: "arrow.clockwise")
        }.buttonStyle(StudioAction()).disabled(model.apps.busy)
          .accessibilityIdentifier("apps.updates")
      } else {
        Button {
          Task { await model.refresh() }
        } label: {
          Image(systemName: "arrow.clockwise").frame(width: 28, height: 28).contentShape(
            Rectangle())
        }.buttonStyle(.plain).help("Refresh (⌘R)").accessibilityLabel("Refresh")
      }
      if model.page != .apps && model.page != .localHelp {
        Button {
          model.addServer()
        } label: {
          Label("Add MCP Server", systemImage: "plus")
        }.buttonStyle(StudioAction(primary: true)).disabled(!model.canAdd)
          .help("Add a provider or your own server (⌘N)").accessibilityIdentifier("server.add")
      }
    }.padding(.trailing, 12).frame(height: 47).background(StudioTheme.header)
  }
}

private struct Consent: View {
  @Bindable var model: Model
  let submission: Submission
  var body: some View {
    VStack(alignment: .leading, spacing: 16) {
      Label("Send to Google Design?", systemImage: "network").font(.title2.bold())
      Text(
        "\(submission.request?.app.name ?? "Neural Hub") will send this value to design.googleapis.com for \(submission.op.name.lowercased())."
      )
      HStack {
        if submission.op.color {
          RoundedRectangle(cornerRadius: 6).fill(Color(hex: submission.summary)).frame(
            width: 48, height: 36)
        }
        Text(submission.summary).font(.body.monospaced()).textSelection(.enabled)
      }
      Text("No account is required. The document and selection stay on this Mac.").foregroundStyle(
        .secondary)
      Divider()
      HStack {
        Button("Cancel") { model.disclosure = nil }.keyboardShortcut(.cancelAction)
        Spacer()
        if let app = submission.request?.app {
          Button("Always allow for " + app.name) {
            Task { await model.submit(submission, consent: "always") }
          }
        }
        Button("Allow Once") { Task { await model.submit(submission, consent: "once") } }
          .buttonStyle(.borderedProminent)
      }
    }.padding(24).frame(width: 530)
  }
}
private struct Activity: View {
  @Bindable var model: Model
  @State private var filter: Editor?
  @State private var sent = false
  var jobs: [Job] { model.snapshot.jobs.filter { filter == nil || $0.app == filter } }
  var body: some View {
    VStack(spacing: 0) {
      HStack {
        Text("Job history").font(StudioTheme.titleFont)
        Spacer()
        Picker("Editor", selection: $filter) {
          Text("All apps").tag(nil as Editor?)
          ForEach(Editor.allCases) { Text($0.name).tag(Optional($0)) }
        }.fixedSize()
      }.padding(14)
      StudioRule()
      List {
        ForEach(jobs) { job in
          HStack(spacing: 14) {
            Image(systemName: job.app.symbol).font(.title2).frame(width: 30).foregroundStyle(
              .secondary)
            VStack(alignment: .leading, spacing: 3) {
              Text(verbatim: job.toolName ?? Operation.named(job.operation)?.name ?? "Provider request").font(.headline)
              Text([job.app.name, job.step?.capitalized, job.planId.map { "Plan " + $0.prefix(6) } ?? String(job.id.prefix(8))].compactMap { $0 }.joined(separator: " · ")).foregroundStyle(.secondary)
            }
            Spacer()
            Text(job.statusLabel)
              .foregroundStyle(job.state == "ready" ? StudioTheme.active : StudioTheme.secondary)
            if job.state == "ready" && job.delivery != "delivered" && job.delivery != "offered"
              && [.audacity, .chroma].contains(job.app)
              && ["image.swatch.v1", "audio.tone.v1"].contains(job.operation)
            {
              Button("Send to OVP Studio") {
                Task {
                  await model.write("handoffs.create", ["jobId": job.id, "recipient": "ovp"])
                  sent = model.error == nil
                }
              }
            }
            if ["queued", "dispatching"].contains(job.state) {
              Button("Cancel") { Task { await model.write("jobs.cancel", ["jobId": job.id]) } }
            }
          }.padding(.vertical, 7).accessibilityElement(children: .contain)
        }
      }.overlay {
        if jobs.isEmpty {
          ContentUnavailableView(
            "No activity yet", systemImage: "waveform.path.ecg",
            description: Text("Completed requests and work in progress will appear here."))
        }
      }.alert("Ready in OVP Studio", isPresented: $sent) {
        Button("OK", role: .cancel) {}
      } message: {
        Text(
          "Open the destination project and choose Import from Neural Hub within ten minutes. You’ll review the cut before importing."
        )
      }
      .scrollContentBackground(.hidden)
    }
  }
}
private struct SettingsView: View {
  @AppStorage("studioAppearance") private var appearance = "Dark"
  @Bindable var model: Model
  var body: some View {
    Form {
      Section("Appearance") {
        Picker("Studio theme", selection: $appearance) {
          ForEach(["Dark", "Light", "System"], id: \.self) { Text($0) }
        }.pickerStyle(.segmented).fixedSize()
      }
      Section("Network") {
        Toggle(
          "Offline Mode",
          isOn: Binding(
            get: { model.snapshot.offline },
            set: { v in Task { await model.write("settings.set", ["offline": v]) } }))
        Text("Offline Mode keeps Hub on this Mac. Online update checks, downloads and remote providers are unavailable.")
          .foregroundStyle(.secondary)
      }
      Section("Updates") {
        @Bindable var reminders = model.apps.reminders
        Toggle("Automatically check for updates", isOn: $reminders.enabled)
        Text("Hub checks your installer folder at launch and every six hours. When online, it also checks the suite website. You choose when to download and install.")
          .foregroundStyle(.secondary)
      }
      Section("MCP servers") {
        LabeledContent("Provider accounts", value: "This Hub session")
        Text(
          "Closing Hub clears sign-in details. Editor permissions and Offline Mode are saved on this Mac."
        ).foregroundStyle(.secondary)
        HStack {
          Button("Manage Connections") { model.go(.connections) }
          Button("Add Server URL…") { model.addServer("custom.http") }.disabled(!model.canAdd)
          Button("Choose Local Program…") { model.addServer("custom.stdio") }.disabled(
            !model.canAdd)
        }
      }
      Section("Local AI") {
        Button("Manage the shared help model…") { model.go(.localHelp) }
      }
      Section("Storage") {
        LabeledContent("Lucide icons", value: "12 installed · ISC")
        LabeledContent("Unclaimed media", value: "72 hours")
        LabeledContent("Received media", value: "24 hours")
        Button("Remove Expired Copies") { Task { await model.write("storage.prune", [:]) } }
      }
      Section("Diagnostics") {
        Button("Review Diagnostic Report") { Task { await model.exportDiagnostics() } }
        if let text = model.diagnostics {
          Text(text).font(.body.monospaced()).textSelection(.enabled)
          Button("Save Report…") {
            let panel = NSSavePanel()
            panel.allowedContentTypes = [.plainText]
            panel.nameFieldStringValue = "Neural Hub diagnostics.txt"
            if panel.runModal() == .OK, let url = panel.url {
              do { try text.write(to: url, atomically: true, encoding: .utf8) } catch {
                model.error = error.localizedDescription
              }
            }
          }
        }
      }
    }.formStyle(.grouped).scrollContentBackground(.hidden)
  }
}
