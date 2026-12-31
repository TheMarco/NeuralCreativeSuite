import AppKit
import SwiftUI

extension Color {
  init(hex: String) {
    let bits = Int(hex.dropFirst(), radix: 16) ?? 0
    self.init(
      .sRGB, red: Double(bits >> 16) / 255, green: Double((bits >> 8) & 255) / 255,
      blue: Double(bits & 255) / 255)
  }
  var sRGB: String {
    guard let c = NSColor(self).usingColorSpace(.sRGB) else { return "#16697A" }
    return String(
      format: "#%02X%02X%02X", Int((c.redComponent * 255).rounded()),
      Int((c.greenComponent * 255).rounded()), Int((c.blueComponent * 255).rounded()))
  }
}

struct Discover: View {
  @Bindable var model: Model
  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 17) {
        if let text = model.completion {
          StudioHeading(
            text,
            model.submitting
              ? "Hub is preparing your item."
              : "Open the editor to review it, or check Activity for details.")
          if model.submitting {
            ProgressView().controlSize(.small)
          } else {
            HStack {
              Button("Return to Editor") { NSApp.hide(nil) }.buttonStyle(
                StudioAction(primary: true))
              Button("Show Activity") { model.go(.activity) }.buttonStyle(StudioAction())
            }
          }
        } else if model.composing {
          HStack {
            Button {
              model.composing = false
              model.result = nil
            } label: {
              Label(
                model.request == nil ? "Back to Discover" : "Change tool",
                systemImage: "chevron.left")
            }
            .buttonStyle(.link).disabled(model.submitting)
            Spacer()
            if let item = model.request {
              Label("Create for " + item.app.name, systemImage: item.app.symbol).foregroundStyle(
                StudioTheme.accent)
            } else {
              Label("Preview in Hub", systemImage: "macwindow").foregroundStyle(
                StudioTheme.secondary)
            }
          }
          Composer(model: model)
          if model.request == nil {
            Text("To send a result to a project, start with Create in Neural Hub… from the editor.")
              .foregroundStyle(StudioTheme.secondary)
          }
        } else {
          Browse(model: model)
        }
      }.padding(20).frame(maxWidth: 1080, alignment: .leading)
    }.id(
      (model.requestID ?? "") + (model.topic?.id ?? "")
        + (model.composing ? model.operation.id : ""))
  }
}

private struct Composer: View {
  @Bindable var model: Model
  var op: Operation { model.operation }
  var disabled: Bool {
    model.submitting || !model.connected
      || (op.remote && (model.snapshot.offline || model.snapshot.googleDisabled == true))
      || !model.choices.contains(op)
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 16) {
      StudioHeading(op.name, op.explanation)
      if op.id == "icon.search.v1" {
        IconBrowser(model: model)
      } else if op.color {
        HStack(spacing: 16) {
          ColorPicker(
            "Seed color",
            selection: Binding(get: { Color(hex: model.seed) }, set: { model.seed = $0.sRGB }),
            supportsOpacity: false
          )
          .labelsHidden().scaleEffect(1.4).padding(.horizontal, 6)
          TextField("Hex", text: $model.seed).font(.body.monospaced()).textFieldStyle(
            .roundedBorder
          ).frame(width: 100)
          ForEach(["#16697A", "#3C62E7", "#7B4DAC", "#CA4553", "#D98D27", "#419655"], id: \.self) {
            hex in
            Button {
              model.seed = hex
            } label: {
              Circle().fill(Color(hex: hex)).frame(width: 24, height: 24)
                .overlay(Circle().strokeBorder(.primary.opacity(0.12)))
            }.buttonStyle(.plain).help(hex).accessibilityLabel("Choose " + hex)
          }
          Spacer()
        }.frame(minHeight: 54)
      } else if op.audio {
        VStack(alignment: .leading) {
          HStack(spacing: 10) {
            ForEach(0..<48, id: \.self) { i in
              let wave = abs(sin(Double(i) * model.frequency / 600))
              Capsule().fill(StudioTheme.accent).frame(maxWidth: 5).frame(height: 6 + wave * 40)
            }
          }.frame(height: 52).accessibilityHidden(true)
          Slider(value: $model.frequency, in: 20...2000, step: 1) { Text("Frequency") }
          HStack {
            Text("\(Int(model.frequency)) Hz").monospacedDigit()
            Spacer()
            Stepper(
              "Duration  \(model.duration,specifier:"%.1f") s", value: $model.duration,
              in: 0.1...10, step: 0.1
            ).fixedSize()
          }
        }
      } else {
        TextField(
          op.id == "font.find.v1" ? "Language, such as en_Latn" : "Search by name",
          text: $model.query
        )
        .textFieldStyle(.roundedBorder).controlSize(.large)
      }
      HStack {
        let destination = op.remote ? "Google Design · design.googleapis.com" : "On this Mac"
        Label(destination, systemImage: op.remote ? "network" : "internaldrive").foregroundStyle(
          .secondary)
        Spacer()
        if op.remote && (model.snapshot.offline || model.snapshot.googleDisabled == true) {
          Button("Connect Google Design…") { model.addServer("google.design") }
        }
        if let request = model.request, !model.submitting {
          Button("Cancel Request") {
            Task { await model.write("composer.dismiss", ["id": request.id]) }
          }
        }
        if model.submitting { ProgressView().controlSize(.small) }
        Button(model.request == nil ? "Preview" : "Create for Review") { model.prepare() }
          .buttonStyle(StudioAction(primary: true)).disabled(disabled)
      }
      if let out = model.result {
        Divider()
        OutputView(output: out)
      }
    }.padding(17).background(StudioTheme.panel, in: RoundedRectangle(cornerRadius: 7))
      .overlay(
        RoundedRectangle(cornerRadius: 7).strokeBorder(StudioTheme.line).allowsHitTesting(false))
  }
}
private struct IconBrowser: View {
  @Bindable var model: Model
  private let names = [
    "star", "heart", "camera", "sun", "search", "music", "house", "feather", "circle", "mountain",
    "bird", "sparkles",
  ]
  var body: some View {
    VStack(alignment: .leading, spacing: 12) {
      LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 6), spacing: 8)
      {
        ForEach(names, id: \.self) { name in
          let active = model.query == name
          Button {
            model.query = name
            model.result = nil
          } label: {
            VStack(spacing: 7) {
              if let url = Bundle.main.url(
                forResource: name, withExtension: "svg", subdirectory: "Lucide"),
                let image = NSImage(contentsOf: url)
              {
                Image(nsImage: image).renderingMode(.template).resizable().scaledToFit().frame(
                  width: 25, height: 25)
              } else {
                Image(systemName: "square.dashed").frame(height: 25)
              }
              Text(name.capitalized).font(.caption).lineLimit(1)
            }.frame(maxWidth: .infinity, minHeight: 70)
              .foregroundStyle(active ? StudioTheme.accent : .primary)
              .background(
                active ? StudioTheme.accent.opacity(0.12) : Color.primary.opacity(0.035),
                in: RoundedRectangle(cornerRadius: 9)
              )
              .overlay(
                RoundedRectangle(cornerRadius: 9).strokeBorder(active ? StudioTheme.accent : .clear)
              )
              .contentShape(Rectangle())
          }.buttonStyle(.plain).accessibilityAddTraits(active ? .isSelected : [])
        }
      }
      Text("Lucide · Editable paths · ISC license").font(.caption).foregroundStyle(.secondary)
    }
  }
}
private struct OutputView: View {
  let output: Output
  var body: some View {
    if let message = output.message {
      Label(message, systemImage: "checkmark.circle").foregroundStyle(.secondary)
    }
    if let roles = output.roles {
      if let contrast = output.contrast {
        Text("Foreground contrast  \(contrast, specifier: "%.2f") ∶ 1 · sRGB")
          .font(.callout).foregroundStyle(.secondary)
      }
      ScrollView {
        LazyVGrid(
          columns: [GridItem(.adaptive(minimum: 165), spacing: 10)], alignment: .leading, spacing: 9
        ) {
          ForEach(roles.keys.sorted(), id: \.self) { role in
            let hex = roles[role] ?? "#000000"
            HStack {
              RoundedRectangle(cornerRadius: 5).fill(Color(hex: hex)).frame(width: 32, height: 32)
              VStack(alignment: .leading) {
                Text(role.replacingOccurrences(of: "_", with: " ")).lineLimit(1).help(role)
                Text(hex).font(.caption.monospaced()).foregroundStyle(.secondary).textSelection(
                  .enabled)
              }
              Spacer()
            }
          }
        }
      }.frame(height: roles.count > 3 ? 166 : 82)
    }
    if let matches = output.matches {
      if matches.isEmpty {
        Text("No matches").foregroundStyle(.secondary)
      } else if output.kind == "svg.v1" {
        Label(matches.joined(separator: " · ").capitalized, systemImage: "checkmark.circle")
        if let version = output.version, let by = output.attribution, let license = output.license {
          Text("\(by) · \(version) · \(license)").font(.caption).foregroundStyle(.secondary)
        }
      } else {
        NameResults(
          names: matches, total: output.total ?? matches.count,
          fonts: output.kind == "fontMatches.v1")
      }
    }
  }
}

private struct NameResults: View {
  let names: [String]
  let total: Int
  let fonts: Bool
  @State private var installed = Set<String>()

  var body: some View {
    VStack(alignment: .leading, spacing: 8) {
      Text(
        total == 1
          ? "1 match"
          : names.count == total ? "\(total) matches" : "First \(names.count) of \(total) matches"
      )
      .font(.headline)
      Text(
        fonts
          ? "Availability is checked on this Mac. No fonts are downloaded."
          : "Material Symbols names only. Use the matching symbol library in your editor."
      )
      .foregroundStyle(.secondary)
      ScrollView {
        LazyVStack(alignment: .leading, spacing: 0) {
          ForEach(names.indices, id: \.self) { index in
            let name = names[index]
            let available = installed.contains(name.lowercased())
            HStack {
              Text(verbatim: name).textSelection(.enabled)
              Spacer()
              if fonts {
                if available,
                  let face = NSFontManager.shared.font(
                    withFamily: name, traits: [], weight: 5, size: 17),
                  face.familyName?.lowercased() == name.lowercased()
                {
                  Text("Aa 123").font(Font(face))
                }
                Text(available ? "Installed" : "Not installed")
                  .font(.caption).foregroundStyle(.secondary).frame(width: 90, alignment: .trailing)
              }
              Button {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(name, forType: .string)
              } label: {
                Image(systemName: "doc.on.doc")
              }.buttonStyle(.borderless).accessibilityLabel("Copy " + name).help("Copy name")
            }.padding(.vertical, 7).padding(.trailing, 12)
            Divider()
          }
        }
      }.frame(height: min(180, CGFloat(names.count) * 40))
    }
    .task(id: fonts) {
      if fonts {
        installed = Set(NSFontManager.shared.availableFontFamilies.map { $0.lowercased() })
      }
    }
  }
}
