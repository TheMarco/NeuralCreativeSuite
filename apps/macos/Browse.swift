import SwiftUI

enum Topic: String, CaseIterable, Identifiable {
  case image = "Images & video"
  case vector = "Vector artwork"
  case audio = "Music & speech"
  case design = "Colors, fonts & icons"
  var id: String { rawValue }
  var symbol: String {
    switch self {
    case .image: "photo.on.rectangle"
    case .vector: "point.topleft.down.to.point.bottomright.curvepath"
    case .audio: "waveform"
    case .design: "swatchpalette"
    }
  }
  var summary: String {
    switch self {
    case .image: "Create, edit or upscale images and generate video."
    case .vector: "Find a vector service or try an editable icon."
    case .audio: "Find services for music, voices and sound effects."
    case .design: "Build a palette, find typefaces or browse symbols."
    }
  }
  func contains(_ p: Provider) -> Bool {
    switch self {
    case .image: return p.id.hasPrefix("chroma.") || ["recraft.remote", "dreamina.remote"].contains(p.id)
    case .vector: return ["recraft.remote", "chroma.fal"].contains(p.id)
    case .audio:
      return p.id.hasPrefix("audio.")
        || ["chroma.scenario", "chroma.replicate", "chroma.fal"].contains(p.id)
    case .design: return p.google
    }
  }
  var tools: [Operation] {
    Operation.all.filter { op in
      switch self {
      case .image: op.kind == "image.png.v1"
      case .vector: op.kind == "svg.v1"
      case .audio: op.audio
      case .design: op.remote || ["paletteRoles.v1", "fontMatches.v1", "svg.v1"].contains(op.kind)
      }
    }
  }
}
extension Operation {
  var explanation: String {
    switch id {
    case "icon.search.v1": "Choose an editable vector icon."
    case "palette.local.v1": "Make a palette from one color."
    case "font.search.v1": "Find font families by name."
    case "audio.tone.v1": "Generate a test tone for checking audio levels."
    case "image.swatch.v1": "Make a solid-color PNG."
    case "palette.generate.v1": "Get a Material palette for a color."
    case "font.find.v1": "Look up Google Fonts by language."
    case "icon.find.v1": "Find Material Symbols by name."
    default: name
    }
  }
}

struct Browse: View {
  @Bindable var model: Model
  var body: some View {
    if let request = model.request {
      HStack {
        StudioHeading("Create for " + request.app.name, request.agent == true
          ? "Review the agent’s proposed tool and inputs." : "Choose what to send back to your project.")
        Spacer()
        Button("Cancel Request") {
          Task { await model.write("composer.dismiss", ["id": request.id]) }
        }
        .buttonStyle(StudioAction())
      }
      if let plan = request.planId {
        GatewayPlan(model: model, plan: plan).id(plan)
      }
      CreativeChoices(model: model, request: request)
      if request.agent != true {
        if model.choices.isEmpty && !model.accounts.contains(where: { ($0.editorTools?[request.app.id] ?? 0) > 0 }) {
          Text("No matching tools are enabled. Review this editor’s access to continue.")
          Button("Review Access") { model.selectEditor(request.app) }.buttonStyle(
            StudioAction(primary: true))
        } else {
          ToolList(model: model, items: model.choices)
        }
      }
    } else if let topic = model.topic {
      Button {
        model.topic = nil
        model.search = ""
      } label: {
        Label("All tasks", systemImage: "chevron.left")
      }.buttonStyle(.link)
      StudioHeading(topic.rawValue, topic.summary)
      let services = model.providers.filter(topic.contains)
      if !services.isEmpty {
        ServiceList(model: model, services: services)
      }
      if !topic.tools.isEmpty {
        DisclosureGroup("Preview tools in Hub") {
          ToolList(model: model, items: topic.tools).padding(.top, 8)
        }.font(.headline)
      }
    } else {
      HStack(alignment: .top, spacing: 15) {
        StudioHeading("Browse by task", "Choose what you want to do, or search for a provider.")
        Spacer()
        HubSearch(title: "Find a provider", text: $model.search).frame(width: 192)
      }
      if model.search.isEmpty {
        StudioSection("Creative tasks") {
          ForEach(Topic.allCases) { t in
            BrowseButton(
              title: t.rawValue, description: t.summary, symbol: t.symbol, action: "Browse"
            ) { model.topic = t }
          }
        }
        HStack {
          Image(systemName: "link").foregroundStyle(StudioTheme.muted)
          Text("Already know your provider?").foregroundStyle(StudioTheme.secondary)
          Button("Show all MCP servers") { model.go(.connections) }.buttonStyle(.link)
        }
      } else {
        let matches = model.providers.filter { !$0.custom && $0.matches(model.search) }
        if matches.isEmpty {
          ContentUnavailableView.search(text: model.search)
        } else {
          ServiceList(model: model, services: matches)
        }
      }
    }
  }
}
private struct ServiceList: View {
  @Bindable var model: Model
  let services: [Provider]
  var body: some View {
    StudioSection("Providers") {
      ForEach(services) { p in
        let connected = model.accounts.contains { $0.provider == p.id }
        ProviderRow(profile: p, action: connected ? "Manage" : p.local ? "Set up…" : "Connect…") {
          model.openServer(p)
        }
      }
    }
  }
}
private struct ToolList: View {
  @Bindable var model: Model
  let items: [Operation]
  var body: some View {
    ForEach([false, true], id: \.self) { remote in
      let tools = items.filter { $0.remote == remote }
      if !tools.isEmpty {
        StudioSection(remote ? "Google Design" : "On this Mac") {
          ForEach(tools) { op in
            let needsSetup =
              op.remote && (model.snapshot.offline || model.snapshot.googleDisabled == true)
            BrowseButton(
              title: op.name, description: op.explanation, symbol: op.symbol,
              action: needsSetup ? "Connect…" : model.request == nil ? "Preview" : "Select"
            ) {
              if needsSetup { model.addServer("google.design") } else { model.choose(op) }
            }.disabled(model.submitting)
          }
        }
      }
    }
  }
}
private struct BrowseButton: View {
  let title: String
  let description: String
  let symbol: String
  let action: String
  var select: () -> Void
  @State private var hover = false
  var body: some View {
    Button(action: select) {
      HStack(spacing: 12) {
        Image(systemName: symbol).font(.system(size: 18)).foregroundStyle(StudioTheme.accent).frame(
          width: 34)
        VStack(alignment: .leading, spacing: 4) {
          Text(title).font(.headline)
          Text(description).font(.callout).foregroundStyle(StudioTheme.secondary)
        }
        Spacer()
        Text(action).font(StudioTheme.controlFont).foregroundStyle(
          hover ? StudioTheme.accent : StudioTheme.secondary)
        Image(systemName: "chevron.right").font(.caption).foregroundStyle(StudioTheme.muted)
      }.padding(.horizontal, 15).frame(minHeight: 65)
        .background(hover ? StudioTheme.line : .clear)
        .overlay(alignment: .bottom) { StudioRule().padding(.leading, 61) }
        .contentShape(Rectangle())
    }.buttonStyle(.plain).onHover { hover = $0 }.accessibilityLabel(title).accessibilityHint(
      description)
  }
}
