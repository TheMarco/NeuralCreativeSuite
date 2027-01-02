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
  struct Price: Decodable {
    let state: String
    let credits: Int?
    let approvalId, error, priceKind, estimateText: String?
    var display: String? {
      guard state == "quoted", priceKind == "estimate", approvalId?.isEmpty == false else { return nil }
      if let estimateText, !estimateText.isEmpty { return estimateText }
      if let credits, credits >= 0 { return "\(credits) credits" }
      return nil
    }
  }
  let reviewEstimate: Price?
  let agentEntries: [String: String]?
  let videoQuote, estimateOnly, structured, verified: Bool?
  var priced: Bool { videoQuote == true || estimateOnly == true }
  let step, schemaText, proposalText, approvalReason: String?
  var isGeneration: Bool { step == nil || step == "generate" }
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
    if structured == true {
      let text = proposalText ?? entries["json"] ?? "{}"
      return (try? JSONSerialization.jsonObject(with: Data(text.utf8))) as? [String: Any]
    }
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
struct CreativeResponse: Decodable { let actions: [CreativeAction] }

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
                  Text(action.verified == true ? "Verified" : "Experimental").font(.caption)
                  Text(action.isGeneration ? action.format : (action.step ?? "").capitalized).foregroundStyle(StudioTheme.secondary)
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
        if let proposal = actions.first(where: { $0.agentEntries != nil }) {
          selected = proposal.id
          if proposal.videoQuote == true {
            message = "Hub requests a price on a new Dreamina canvas. Review the price and settings before rendering."
          } else if proposal.estimateOnly == true {
            message = "Review the estimated credits and settings before generating one result."
          } else {
            message = "An editor agent prepared this request. Check the inputs and any provider charges before choosing Run once."
          }
        }
        if actions.isEmpty && request.agent == true {
          message = "The proposed tool or its permissions changed. Cancel this request and refresh the tool list in the editor."
        } else if actions.isEmpty && model.accounts.contains(where: { !$0.expired && $0.provider != "google.design" }) {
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
  @State private var price: CreativeAction.Price?
  @State private var pricing = false
  @State private var priceError: String?
  private func fetchPrice() async {
    guard let args = action.arguments(action.agentEntries ?? entries) else { return }
    do {
      while !Task.isCancelled, model.requestID == request.id {
        let reply: CreativeAction.Price = try await model.broker.call("servers.quote", [
          "id": request.id, "account": action.account, "token": action.token,
          "args": args, "consent": "quote",
        ])
        if reply.state == "pricing" {
          try await Task.sleep(for: .seconds(1))
          continue
        }
        guard !Task.isCancelled else { return }
        if reply.display != nil {
          price = reply
        } else {
          priceError = reply.error == "OUTCOME_UNKNOWN"
            ? HubFailure(code: "OUTCOME_UNKNOWN").localizedDescription
            : "Couldn’t verify the estimate (\(reply.error ?? "unknown")). Hub stopped before rendering."
        }
        pricing = false
        return
      }
    } catch {
      if !Task.isCancelled { priceError = error.localizedDescription; pricing = false }
    }
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 10) {
      Text(account.host ?? account.label).foregroundStyle(.secondary)
      if action.isGeneration && action.declared != true {
        Text("Format inferred from the tool name. If it returns a job number or an unsupported file, you may need to retrieve the result from the provider.").font(.callout)
      }
      if action.isGeneration && action.kind == "svg.v1" {
        Text("Vektor accepts simple SVG shapes and paths up to 32 KB and 33 elements. Use a viewBox and six-digit hex colors. No IDs, comments, version attributes, styles, links or transforms.").font(.callout)
      }
      if action.structured == true {
        if let payload = action.proposalText {
          Text(verbatim: payload).font(.body.monospaced()).textSelection(.enabled)
        } else {
          Text("Tool inputs (JSON object)").font(.headline)
          TextEditor(text: Binding(get: { entries["json"] ?? "{}" }, set: { entries["json"] = $0 }))
            .font(.body.monospaced()).frame(minHeight: 112).accessibilityLabel("Tool inputs")
          if action.arguments(entries) == nil { Text("Enter a valid JSON object.").foregroundStyle(.red) }
        }
        if let schema = action.schemaText {
          DisclosureGroup("Input schema") {
            Text(verbatim: schema).font(.caption.monospaced()).textSelection(.enabled)
          }
        }
      }
      ForEach(action.fields, id: \.name) { field in
        let value = Binding(get: { (action.agentEntries ?? entries)[field.name] ?? "" }, set: { entries[field.name] = $0 })
        let label = field.name + (field.required ? "" : " (optional)")
        let choices = field.type == "boolean" ? ["true", "false"] : field.choices
        if let supplied = action.agentEntries {
          if let text = supplied[field.name] {
            LabeledContent(label) { Text(verbatim: text).textSelection(.enabled) }
          }
        } else if choices.isEmpty {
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
      if action.estimateOnly == true, let supplied = action.agentEntries, let estimate = action.reviewEstimate,
        let amount = estimate.display, let approval = estimate.approvalId {
        Text("Estimated cost · \(amount)").font(.headline)
        Text("Hub rechecks the estimate and stops if it changes. \(account.label) sets the final charge, even if the download fails.").font(.callout)
        Button("Generate once") {
          guard let args = action.arguments(supplied), model.requestID == request.id else { return }
          Task { await model.submitCreative(action, args: args, request: request, approvalId: approval) }
        }.buttonStyle(StudioAction(primary: true))
      } else {
        Button(action.priced ? (action.videoQuote == true && action.agentEntries == nil ? "Create canvas and get quote…" : "Review price…") : "Review request…") {
          price = nil
          pricing = action.priced
          priceError = nil
          reviewing = true
        }
          .buttonStyle(StudioAction(primary: true))
          .disabled(action.arguments(action.agentEntries ?? entries) == nil)
      }
    }.padding(10)
    .sheet(isPresented: $reviewing) {
      VStack(alignment: .leading, spacing: 14) {
        if action.estimateOnly == true {
          Text("Generate one result for \(request.app.name)?").font(.headline)
        } else {
          Text(action.videoQuote == true ? "Review one Dreamina video for \(request.app.name)" : "Run \(action.name) for \(request.app.name)?").font(.headline)
        }
        if let program = action.program {
          Text("Run this local program once? It has your user permissions. Only approve programs you trust.")
          Text(verbatim: ([program.path] + program.args).joined(separator: " ") + "\nSHA-256 " + program.digest).font(.caption.monospaced())
        }
        if action.videoQuote == true {
          Text("Dreamina uses a new canvas in \(account.label) for this quote. Cancelling leaves the canvas in your account. A render may incur charges even if the download fails.")
        } else if action.estimateOnly == true {
          Text("Hub will send these settings to \(account.label) and retrieve one result. The provider may charge you even if the download fails.")
        } else if !action.isGeneration {
          if action.approvalReason == "unverifiedEndpoint" {
            Text("Automatic lookups are off for this server. Review its charges and effects before sending these inputs to \(account.label).")
          } else {
            Text("Hub couldn’t verify that this step is free and leaves existing work unchanged. Review the inputs before sending them to \(account.label).")
          }
        } else {
          Text("Hub will send these values to \(account.label) (\(account.host ?? "local server")) and download the result. The provider may charge you. No project files will be sent.")
        }
        if action.isGeneration && action.declared != true && action.videoQuote != true {
          Text("The output format is inferred. A charge may still apply if Hub cannot import the result.").font(.callout)
        }
        ScrollView {
          VStack(alignment: .leading, spacing: 6) {
            if action.structured == true {
              Text(verbatim: action.proposalText ?? entries["json"] ?? "{}").font(.body.monospaced()).textSelection(.enabled)
            }
            ForEach(action.fields, id: \.name) { field in
              if let value = (action.agentEntries ?? entries)[field.name], !value.isEmpty {
                Text(field.name).font(.headline)
                Text(verbatim: value).textSelection(.enabled)
              }
            }
          }.frame(maxWidth: .infinity, alignment: .leading)
        }
        if let amount = price?.display {
          let provider = action.videoQuote == true ? "Dreamina" : account.label
          Text("Estimated cost · \(amount)").font(.headline)
          Text("Hub rechecks the estimate before submitting and stops if it changes. \(provider) sets the final charge.").font(.callout)
        }
        if let priceError { Text(priceError).foregroundStyle(.red).textSelection(.enabled) }
        HStack {
          Button("Cancel") { reviewing = false }.keyboardShortcut(.cancelAction)
          Spacer()
          if action.priced && price == nil {
            if pricing { ProgressView("Getting price…").controlSize(.small) }
          } else {
            Button(action.estimateOnly == true ? "Generate once" : (price == nil ? "Run once" : "Render once")) {
              guard let args = action.arguments(action.agentEntries ?? entries), model.requestID == request.id else { return }
              let approval = price?.approvalId
              reviewing = false
              Task { await model.submitCreative(action, args: args, request: request, approvalId: approval) }
            }.buttonStyle(StudioAction(primary: true))
          }
        }
      }.padding(22).frame(width: 500, height: 510)
        .task(id: pricing) { if pricing { await fetchPrice() } }
    }.onChange(of: reviewing) { _, value in model.reviewingCreative = value }
      .onDisappear { if reviewing { model.reviewingCreative = false } }
  }
}

extension Model {
  func submitCreative(_ action: CreativeAction, args: [String: Any], request: Request, approvalId: String?) async {
    guard requestID == request.id, !submitting else { return }
    submitting = true
    defer { submitting = false }
    error = nil
    do {
      var payload: [String: Any] = [
        "id": request.id, "account": action.account, "token": action.token,
        "args": args, "consent": "once", "programDigest": action.program?.digest ?? "",
      ]
      if let approvalId {
        payload["approvalId"] = approvalId
        payload["priceKind"] = "estimate"
      }
      let response: Output = try await broker.call("servers.create", payload)
      await trackDelivery(response, to: request)
    } catch { self.error = error.localizedDescription }
  }
}
