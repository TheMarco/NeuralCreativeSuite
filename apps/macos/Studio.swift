import AppKit
import SwiftUI

private struct RailItem: View {
  var title: String
  var symbol: String
  var selected: Bool
  var count = 0
  var action: () -> Void
  @State private var hover = false
  var body: some View {
    Button(action: action) {
      HStack(spacing: 9) {
        Image(systemName: symbol).font(.system(size: 13, weight: .medium)).frame(width: 18)
        Text(title).font(.system(size: 13, weight: selected ? .semibold : .medium))
        Spacer(minLength: 3)
        if count > 0 { Text(String(count)).font(StudioTheme.captionFont).monospacedDigit() }
      }
      .padding(.horizontal, 10)
      .frame(maxWidth: .infinity, minHeight: 34)
      .foregroundStyle(selected ? StudioTheme.accent : Color.primary)
      .background(
        selected ? StudioTheme.accent.opacity(0.15) : hover ? StudioTheme.line : .clear,
        in: RoundedRectangle(cornerRadius: 5)
      )
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain).onHover { hover = $0 }
    .accessibilityLabel(title).accessibilityAddTraits(selected ? .isSelected : [])
  }
}

extension Editor {
  static let suite: [Editor] = [.chroma, .vektor, .audacity, .ovp]
  var entry: String {
    switch self {
    case .chroma: "Open the color dock below the swatches."
    case .vektor: "Choose AI & MCP → External MCP."
    case .audacity: "Choose AI & MCP → AI & MCP Studio (Audio Generation)."
    case .ovp: "Open a project and use the File menu."
    case .manager: "Choose a tool in Discover."
    }
  }
  var receives: String {
    switch self {
    case .chroma: "Palettes and color cards"
    case .vektor: "Editable icons and palettes"
    case .audacity: "Audio tracks"
    case .ovp: "Images and audio"
    case .manager: "Previews"
    }
  }
  var bundleName: String {
    switch self {
    case .chroma: "NeuralChroma Mac"
    case .vektor: "NeuralVektor"
    default: name
    }
  }
}

struct StudioSidebar: View {
  @Bindable var model: Model
  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      ScrollView {
        VStack(alignment: .leading, spacing: 3) {
          ForEach([Page.connections, .discover, .activity, .localHelp, .settings]) { page in
            RailItem(
              title: page.rawValue, symbol: page.symbol,
              selected: model.page == page && !(page == .connections && model.accessEditor != nil),
              count: page == .activity
                ? model.snapshot.jobs.filter { ["queued", "dispatching"].contains($0.state) }.count
                : 0
            ) {
              model.go(page)
            }
            .accessibilityIdentifier("go." + page.rawValue.lowercased())
          }
          if !model.open.isEmpty {
            header("Waiting for you")
            ForEach(model.open) { request in
              RailItem(
                title: request.app.name, symbol: request.app.symbol,
                selected: model.requestID == request.id && model.page == .discover
              ) {
                model.target(request)
              }
            }
          }
          header("Editors")
          ForEach(Editor.suite) { app in
            RailItem(
              title: app.name, symbol: app.symbol,
              selected: model.page == .connections && model.accessEditor == app
            ) {
              model.selectEditor(app)
            }.help("View access and instructions for " + app.name)
          }
        }.padding(.horizontal, 9).padding(.vertical, 12)
      }
      StudioRule()
      Button {
        model.go(.settings)
      } label: {
        HStack(spacing: 7) {
          Image(
            systemName: model.connected
              ? (model.snapshot.offline ? "wifi.slash" : "network") : "exclamationmark.triangle"
          )
          .foregroundStyle(model.connected ? StudioTheme.secondary : StudioTheme.pending)
          Text(
            model.connected
              ? (model.snapshot.offline ? "Offline mode" : "Network enabled") : "Broker unavailable"
          )
          .font(StudioTheme.controlFont)
          Spacer()
          Image(systemName: "chevron.right").font(.caption2)
        }.foregroundStyle(StudioTheme.secondary)
          .padding(.horizontal, 17).frame(minHeight: 40).contentShape(Rectangle())
      }.buttonStyle(.plain).help("Network settings")
    }
    .background(StudioTheme.panel)
    .frame(width: 196)
  }
  private func header(_ text: String) -> some View {
    Text(text).font(StudioTheme.captionFont).foregroundStyle(StudioTheme.muted)
      .padding(.horizontal, 11).padding(.top, 19).padding(.bottom, 5)
  }
}
