import AppKit
import SwiftUI

private struct InstalledEditor: Decodable { let binary: String }

extension Editor {
  var product: Product {
    switch self {
    case .audacity: .audacity
    case .chroma: .chroma
    case .ovp: .ovp
    case .vektor: .vektor
    case .manager: .hub
    }
  }
  var bundleID: String { product.identifier }
}

struct OpenEditorButton: View {
  let model: Model
  let editor: Editor
  var primary = false
  var compact = false
  @State private var opening = false
  @State private var failure: String?
  var body: some View {
    Button {
      opening = true
      Task {
        defer { opening = false }
        do {
          let installed: InstalledEditor = try await model.broker.call(
            "editors.locate", ["editor": editor.id])
          let binary = URL(fileURLWithPath: installed.binary).resolvingSymlinksInPath()
          let app = binary.deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent()
          guard editor != .manager, app.pathExtension == "app", let bundle = Bundle(url: app),
            bundle.bundleIdentifier == editor.bundleID,
            bundle.executableURL?.resolvingSymlinksInPath().path == binary.path
          else { throw HubFailure(code: "EDITOR_CHANGED") }
          if let running = NSRunningApplication.runningApplications(
            withBundleIdentifier: editor.bundleID
          )
          .first(where: { $0.executableURL?.resolvingSymlinksInPath().path == binary.path }) {
            running.activate(options: [.activateAllWindows])
          } else {
            let options = NSWorkspace.OpenConfiguration()
            options.activates = true
            options.createsNewApplicationInstance = false
            _ = try await NSWorkspace.shared.openApplication(at: app, configuration: options)
          }
        } catch { failure = error.localizedDescription }
      }
    } label: {
      if compact {
        Text("Open").frame(minWidth: 55)
      } else {
        Label("Open " + editor.name, systemImage: "arrow.up.right.square")
      }
    }.buttonStyle(StudioAction(primary: primary)).disabled(opening)
      .accessibilityLabel("Open " + editor.name)
      .accessibilityIdentifier("open." + editor.id)
      .alert(
        "Couldn’t open " + editor.name,
        isPresented: Binding(get: { failure != nil }, set: { if !$0 { failure = nil } })
      ) {
        Button("OK") { failure = nil }
      } message: {
        Text(failure ?? "")
      }
  }
}

struct AudioProviderRoute: View {
  let model: Model
  let profile: Provider
  var body: some View {
    StudioSection("For audio work in Audacity Studio") {
      VStack(alignment: .leading, spacing: 8) {
        Text(
          "Choose AI & MCP → AI & MCP Studio (Audio Generation)… → Create in Neural Hub… to see compatible audio tools from \(profile.name)."
        ).fixedSize(horizontal: false, vertical: true)
        Text("Choose a tool and account in Hub. Audacity’s separate Connect option uses its own sign-in.")
          .font(.callout).foregroundStyle(StudioTheme.secondary).fixedSize(
            horizontal: false, vertical: true)
        OpenEditorButton(model: model, editor: .audacity)
      }.padding(13).frame(maxWidth: .infinity, alignment: .leading)
    }
  }
}
