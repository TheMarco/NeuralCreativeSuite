import AppKit
import SwiftUI

@MainActor
final class SetupDelegate: NSObject, NSApplicationDelegate, ObservableObject {
  var installing = false

  func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
    installing ? .terminateCancel : .terminateNow
  }

  func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

  func applicationDidFinishLaunching(_ notification: Notification) {
    NSApp.activate(ignoringOtherApps: true)
  }
}

@main
struct NeuralSetup: App {
  @NSApplicationDelegateAdaptor(SetupDelegate.self) private var delegate

  var body: some Scene {
    Window("Install", id: "setup") {
      SetupView(delegate: delegate)
        .frame(width: 510)
        .background(StudioTheme.canvas)
        .tint(StudioTheme.accent)
    }
    .windowResizability(.contentSize)
    .commands { CommandGroup(replacing: .newItem) {} }
  }
}

private struct SetupView: View {
  let delegate: SetupDelegate
  @State private var setup: Installation?
  @State private var items = [InstallItem]()
  @State private var problem: String?
  @State private var busy = true
  @State private var finished = false
  @State private var status = "Checking this Mac…"
  @State private var worker: Task<[InstallItem], Error>?
  @State private var canceling = false
  @State private var needsRecovery = false

  private var name: String {
    if let setup { return setup.package.primary.product.name }
    let title = Bundle.main.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String
    return title.map { String($0.dropFirst("Install ".count)) } ?? "Neural Hub"
  }
  private var needsHub: Bool { setup?.package.editor != nil && items.first?.action != .keep }
  private var actionTitle: String {
    if needsRecovery { return "Recover and Install" }
    if items.isEmpty { return "Install" }
    let changes = items.filter { $0.action != .keep }
    if changes.isEmpty { return "Finish Setup" }
    if changes.count > 1 { return "Install Both" }
    if needsHub { return "Install Hub" }
    return changes[0].action.rawValue
  }

  private var description: String {
    if needsRecovery {
      return
        "Setup was interrupted. Restore the previous installation and continue with this package. All editors require Neural Hub."
    }
    if finished {
      return setup?.package.editor == nil
        ? "Open Apps in Neural Hub to install your editors. Use Connections to set up a provider."
        : "Open \(name) to start a project. Manage shared connections in Neural Hub."
    }
    if setup?.package.editor != nil {
      return needsHub
        ? "Neural Hub manages connections for all four editors. It’s required and included in this installer."
        : "This Mac already has a compatible Neural Hub. Your other editors will use the same copy."
    }
    return
      "Manage connections for NeuralChroma, NeuralVektor, Audacity Studio and OVP Studio in one place."
  }

  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      HStack(spacing: 15) {
        Image(nsImage: NSApp.applicationIconImage).resizable().frame(width: 68, height: 68)
        VStack(alignment: .leading, spacing: 4) {
          Text(finished ? "\(name) is ready" : "Install \(name)")
            .font(.system(size: 22, weight: .semibold)).tracking(-0.4)
            .accessibilityAddTraits(.isHeader)
          Text(description).foregroundStyle(StudioTheme.secondary)
            .lineSpacing(2).fixedSize(horizontal: false, vertical: true)
        }
      }.padding(.bottom, 21)
      if let problem {
        Label(problem, systemImage: "exclamationmark.triangle")
          .foregroundStyle(StudioTheme.pending).fixedSize(horizontal: false, vertical: true)
          .textSelection(.enabled).padding(.bottom, 16)
      }
      if !items.isEmpty {
        VStack(spacing: 0) {
          ForEach(items, id: \.product.rawValue) { item in
            if item.product != .hub { StudioRule() }
            HStack(spacing: 12) {
              if let icon = Bundle.main.url(
                forResource: item.product.rawValue, withExtension: "icns"),
                let image = NSImage(contentsOf: icon)
              {
                Image(nsImage: image).resizable().frame(width: 32, height: 32)
              }
              VStack(alignment: .leading, spacing: 2) {
                Text(item.product.name).font(.system(size: 13, weight: .semibold))
                Text(
                  item.target.deletingLastPathComponent().path
                    .replacingOccurrences(
                      of: FileManager.default.homeDirectoryForCurrentUser.path + "/", with: "~/")
                )
                .font(.caption).foregroundStyle(StudioTheme.secondary)
              }
              Spacer()
              if finished || item.action == .keep {
                Label(
                  finished ? "Ready" : item.action.rawValue, systemImage: "checkmark.circle.fill"
                )
                .foregroundStyle(StudioTheme.active).font(.callout)
              } else {
                Text(item.action.rawValue).foregroundStyle(StudioTheme.secondary).font(.callout)
              }
            }.padding(.vertical, 11).padding(.horizontal, 14)
          }
        }
        .background(StudioTheme.panel, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).stroke(StudioTheme.line).allowsHitTesting(false))
      }
      HStack(spacing: 9) {
        if busy {
          ProgressView().controlSize(.small)
          Text(canceling ? "Canceling…" : status)
        } else {
          Text(SetupChannel.notice)
        }
      }.font(.callout).foregroundStyle(StudioTheme.secondary).frame(minHeight: 42)
    }
    .padding(.horizontal, 25).padding(.top, 18)
    .safeAreaInset(edge: .bottom, spacing: 0) {
      HStack(spacing: 10) {
        Spacer()
        Button(finished ? "Done" : "Cancel") { cancel() }
          .buttonStyle(StudioAction()).keyboardShortcut(.cancelAction)
          .disabled(canceling || (delegate.installing && status == "Finishing installation…"))
        if finished {
          Button("Open \(name)") { openApp() }
            .buttonStyle(StudioAction(primary: true)).keyboardShortcut(.defaultAction)
        } else if problem != nil {
          Button("Try Again") { Task { await check() } }
            .buttonStyle(StudioAction(primary: true)).keyboardShortcut(.defaultAction)
        } else {
          Button(actionTitle) {
            install()
          }
          .buttonStyle(StudioAction(primary: true)).keyboardShortcut(.defaultAction)
          .disabled(busy || setup == nil)
        }
      }.padding(.horizontal, 24).padding(.vertical, 15).background(StudioTheme.panel)
    }
    .task { await check() }
  }

  @MainActor
  private func check() async {
    busy = true
    status = "Checking this Mac…"
    problem = nil
    defer { busy = false }
    do {
      let result = try await Task.detached {
        guard let resources = Bundle.main.resourceURL else {
          throw SetupError("Missing installer files.")
        }
        let setup = try Installation(resources: resources)
        try SetupFiles.verify(
          Bundle.main.bundleURL, identifier: setup.package.primary.product.installerIdentifier)
        let pending = try setup.needsRecovery()
        return (setup, pending ? [] : try setup.plan(), pending)
      }.value
      setup = result.0
      items = result.1
      needsRecovery = result.2
    } catch { problem = error.localizedDescription }
  }

  @MainActor
  private func cancel() {
    if let worker {
      worker.cancel()
      canceling = true
    } else {
      NSApplication.shared.terminate(nil)
    }
  }

  @MainActor
  private func install() {
    guard let setup, !busy else { return }
    delegate.installing = true
    busy = true
    status = "Checking files…"
    NSApp.windows.first?.standardWindowButton(.closeButton)?.isEnabled = false
    let task = Task.detached(priority: .userInitiated) {
      let result = try setup.install { message in
        Task { @MainActor in status = message }
      }
      // Remember only a successful installation. A moved kit can be selected
      // again from Apps without invalidating the installed editors.
      try? setup.locations.rememberInstallers(
        Bundle.main.bundleURL.deletingLastPathComponent(), automatic: true)
      return result
    }
    worker = task
    Task {
      let result = await task.result
      worker = nil
      busy = false
      delegate.installing = false
      canceling = false
      NSApp.windows.first?.standardWindowButton(.closeButton)?.isEnabled = true
      switch result {
      case .success(let apps):
        items = apps
        needsRecovery = false
        finished = true
      case .failure(let error) where error is CancellationError:
        NSApplication.shared.terminate(nil)
      case .failure(let error): problem = error.localizedDescription
      }
    }
  }

  @MainActor
  private func openApp() {
    guard let target = items.last?.target else { return }
    Task {
      do {
        _ = try await NSWorkspace.shared.openApplication(at: target, configuration: .init())
        NSApplication.shared.terminate(nil)
      } catch { problem = error.localizedDescription }
    }
  }
}
