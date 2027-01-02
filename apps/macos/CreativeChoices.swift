import SwiftUI

struct CreativeAction: Decodable, Identifiable {
  struct Field: Decodable {
    let name, type: String
    let choices: [String]
    let required: Bool
  }
  struct Program: Decodable {
    let path, digest: String
    let args: [String]
  }
  let declared: Bool?
  let program: Program?
  let account, token, name, kind: String
  let fields: [Field]
  var id: String { token }
  var format: String {
    switch kind {
    case "video.mp4.v1": "Video · MP4"
    case "audio.wav.v1": "Audio · WAV"
    case "image.png.v1": "Image · PNG"
    case "svg.v1": "Vector · SVG"
    default: "Media"
    }
  }
  func arguments(_ entries: [String: String]) -> [String: Any]? {
    var result: [String: Any] = [:]
    for field in fields {
      guard let value = entries[field.name], !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
        if field.required { return nil }
        continue
      }
      guard field.choices.isEmpty || field.choices.contains(value) else { return nil }
      switch field.type {
      case "string": result[field.name] = value
      case "boolean":
        guard let value = Bool(value) else { return nil }
        result[field.name] = value
      case "integer":
        guard let value = Int(value) else { return nil }
        result[field.name] = value
      case "number":
        guard let value = Double(value), value.isFinite else { return nil }
        result[field.name] = value
      default: return nil
      }
    }
    return result.isEmpty ? nil : result
  }
}
private struct CreativeResponse: Decodable { let actions: [CreativeAction] }

struct CreativeChoices: View {
  @Bindable var model: Model
  let request: Request
  @State private var actions: [CreativeAction] = []
  @State private var selected: String?
  @State private var message: String?
  private var refreshKey: String {
    let accounts = model.accounts.map { "\($0.id) \($0.verified) \($0.status)" }
    let grants = model.snapshot.connections.map { "\($0.id) \($0.epoch)" }
    return ([request.id, String(model.snapshot.offline)] + accounts + grants).joined(separator: "|")
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      if let message {
        Text(message).foregroundStyle(StudioTheme.secondary)
      }
      ForEach(model.accounts) { account in
        let matches = actions.filter { $0.account == account.id }
        if !matches.isEmpty {
          StudioSection(account.label) {
            ForEach(matches) { action in
              DisclosureGroup(isExpanded: Binding(
                get: { selected == action.id },
                set: { selected = $0 ? action.id : nil }
              )) {
                CreativeForm(model: model, request: request, account: account, action: action)
              } label: {
                HStack {
                  Text(action.name).font(.headline)
                  Spacer()
                  Text(action.format).foregroundStyle(StudioTheme.secondary)
                }
              }.padding(12)
            }
          }
        }
      }
    }
    .disabled(model.submitting)
    .task(id: refreshKey) {
      actions = []
      selected = nil
      message = nil
      guard !model.snapshot.offline else { return }
      do {
        let reply: CreativeResponse = try await model.broker.call("servers.actions", ["id": request.id])
        guard !Task.isCancelled, model.requestID == request.id else { return }
        actions = reply.actions
        if actions.isEmpty && model.accounts.contains(where: { !$0.expired && $0.provider != "google.design" }) {
          message = "No connected tool can return a supported file for this request. Check editor access and the provider’s tool list in Connections."
        }
      } catch {
        if !Task.isCancelled { message = error.localizedDescription }
      }
    }
  }
}

private struct CreativeForm: View {
  @Bindable var model: Model
  let request: Request
  let account: ServerAccount
  let action: CreativeAction
  @State private var entries: [String: String] = [:]
  @State private var reviewing = false
  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      Text(account.host ?? account.label).foregroundStyle(.secondary)
      if action.declared != true {
        Text("Format inferred from the tool name. If it returns a job number or an unsupported file, you may need to retrieve the result from the provider.").font(.callout)
      }
      if action.kind == "svg.v1" {
        Text("Vektor accepts simple SVG shapes and paths up to 32 KB and 33 elements. Use a viewBox and six-digit hex colors. No IDs, comments, version attributes, styles, links or transforms.").font(.callout)
      }
      ForEach(action.fields, id: \.name) { field in
        let value = Binding(get: { entries[field.name] ?? "" }, set: { entries[field.name] = $0 })
        let label = field.name + (field.required ? "" : " (optional)")
        let choices = field.type == "boolean" ? ["true", "false"] : field.choices
        if choices.isEmpty {
          LabeledContent(label) {
            TextField(field.type == "string" ? "Enter text" : "Enter a number", text: value, axis: .vertical)
              .lineLimit(1...5).textFieldStyle(.roundedBorder)
          }
        } else {
          Picker(label, selection: value) {
            Text("Choose…").tag("")
            ForEach(choices, id: \.self) { Text($0).tag($0) }
          }
        }
      }
      Button("Review request…") { reviewing = true }
        .buttonStyle(StudioAction(primary: true))
        .disabled(action.arguments(entries) == nil)
    }.padding(10)
    .sheet(isPresented: $reviewing) {
      VStack(alignment: .leading, spacing: 14) {
        Text("Run \(action.name) for \(request.app.name)?").font(.headline)
        if let program = action.program {
          Text("Run this local program once? It has your user permissions. Only approve programs you trust.")
          Text(verbatim: ([program.path] + program.args).joined(separator: " ") + "\nSHA-256 " + program.digest).font(.caption.monospaced())
        }
        Text("Hub will send these values to \(account.label) (\(account.host ?? "local server")) and download the result. The provider may charge you. No project files will be sent.")
        if action.declared != true {
          Text("The output format is inferred. A charge may still apply if Hub cannot import the result.").font(.callout)
        }
        ScrollView {
          VStack(alignment: .leading, spacing: 6) {
            ForEach(action.fields, id: \.name) { field in
              if let value = entries[field.name], !value.isEmpty {
                Text(field.name).font(.headline)
                Text(verbatim: value).textSelection(.enabled)
              }
            }
          }.frame(maxWidth: .infinity, alignment: .leading)
        }
        HStack {
          Button("Cancel") { reviewing = false }.keyboardShortcut(.cancelAction)
          Spacer()
          Button("Run once") {
            guard let args = action.arguments(entries), model.requestID == request.id else { return }
            reviewing = false
            Task { await model.submitCreative(action, args: args, request: request) }
          }.buttonStyle(StudioAction(primary: true))
        }
      }.padding(22).frame(width: 500, height: 510)
    }.onChange(of: reviewing) { _, value in model.reviewingCreative = value }
      .onDisappear { if reviewing { model.reviewingCreative = false } }
  }
}

extension Model {
  func submitCreative(_ action: CreativeAction, args: [String: Any], request: Request) async {
    guard requestID == request.id, !submitting else { return }
    submitting = true
    defer { submitting = false }
    error = nil
    do {
      let response: Output = try await broker.call("servers.create", [
        "id": request.id, "account": action.account, "token": action.token,
        "args": args, "consent": "once", "programDigest": action.program?.digest ?? "",
      ])
      await trackDelivery(response, to: request)
    } catch { self.error = error.localizedDescription }
  }
}
