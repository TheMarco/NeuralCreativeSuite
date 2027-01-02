import SwiftUI

// Only the manager can inspect accounts. Report text comes from a separate,
// allowlisted broker response. Copying it never includes the displayed schema.
struct GatewayInspector: View {
  @Bindable var model: Model
  let account: ServerAccount
  struct Route: Decodable, Identifiable {
    let toolId, name, kind, step: String
    let enabled, verified: [Editor]
    let approval: String?
    var id: String { toolId }
  }
  struct Details: Decodable { let report: String; let tools: [Route] }
  struct Schema: Decodable { let schema: String }
  @State private var expanded = false
  @State private var info: Details?
  @State private var schema: Schema?
  @State private var selection = ""
  @State private var error: String?
  @State private var copied = false
  @State private var revision = 0
  var body: some View {
    DisclosureGroup("Editor workflows and diagnostics", isExpanded: $expanded) {
      VStack(alignment: .leading, spacing: 10) {
        Text("Connected means Hub can list tools. Verified means the editor received a validated result from this account and tool version. Other workflows are experimental.")
          .font(.callout)
        if let info {
          if info.tools.isEmpty { Text("No compatible editor workflows found.") }
          ForEach(info.tools) { row in
            VStack(alignment: .leading) {
              Button {
                selection = selection == row.id ? "" : row.id
              } label: {
                Label(row.name + " · " + row.step + " · " + row.kind,
                      systemImage: selection == row.id ? "chevron.down" : "chevron.right")
              }.buttonStyle(.plain)
              Text("Enabled for " + (row.enabled.isEmpty ? "no editors" : row.enabled.map(\.name).joined(separator: ", ")))
                .font(.caption).foregroundStyle(.secondary)
              Text(row.approval == "automatic" ? "Runs automatically" : row.approval == "quoteThenOnce" ? "Review price before rendering" : "Requires review")
                .font(.caption)
              Text(row.verified.isEmpty ? "Experimental" : "Verified in " + row.verified.map(\.name).joined(separator: ", "))
                .font(.caption)
              if selection == row.id, let schema {
                Text(verbatim: schema.schema).font(.caption.monospaced()).textSelection(.enabled)
              }
            }
          }
          DisclosureGroup("Review diagnostic report") {
            Text("Includes tool names, schema fingerprints, timestamps and error codes. Excludes prompts, account labels, files, credentials and provider job IDs.").font(.callout)
            Text(verbatim: info.report).font(.caption.monospaced()).textSelection(.enabled)
            Button(copied ? "Copied" : "Copy report") {
              NSPasteboard.general.clearContents()
              copied = NSPasteboard.general.setString(info.report, forType: .string)
            }
          }
        } else if error == nil { ProgressView() }
        if let error { Text(error).foregroundStyle(.red) }
        Button("Refresh diagnostics") { revision += 1 }
      }.padding(8)
    }
    .task(id: "\(expanded)-\(revision)") {
      guard expanded else { return }
      error = nil
      selection = ""
      info = nil
      copied = false
      do {
        let details: Details = try await model.broker.call("servers.diagnostics", ["account": account.id])
        if !Task.isCancelled { info = details }
      } catch { if !Task.isCancelled { self.error = error.localizedDescription } }
    }
    .task(id: selection) {
      schema = nil
      guard !selection.isEmpty else { return }
      do {
        let data: Schema = try await model.broker.call("servers.diagnostics", ["account": account.id, "toolId": selection])
        if !Task.isCancelled { schema = data }
      } catch { if !Task.isCancelled { self.error = error.localizedDescription } }
    }
  }
}

struct GatewayPlan: View {
  @Bindable var model: Model
  let plan: String
  @State private var expanded = false
  private var pending: [Request] { model.open.filter { $0.planId == plan }.reversed() }
  var body: some View {
    StudioSection("Plan · \(pending.count) awaiting review") {
      VStack(alignment: .leading, spacing: 8) {
        ForEach(pending) { row in
          Button {
            model.target(row)
          } label: {
            Label((row.toolName ?? "Request") + " · " + String(row.id.prefix(6)),
                  systemImage: model.requestID == row.id ? "checkmark.circle.fill" : "circle")
          }.buttonStyle(.plain)
        }
        HStack {
          if pending.count > 1 {
            Button("Review plan…") { expanded = true }
          }
          Button("Dismiss remaining requests") {
            let rows = pending
            Task {
              for row in rows { await model.write("composer.dismiss", ["id": row.id]) }
            }
          }
        }
        Text("Dismissing requests leaves submitted jobs alone. Follow them in Activity.").font(.caption)
      }.padding(12)
    }
    .disabled(model.submitting)
    .sheet(isPresented: $expanded) {
      ReviewPlan(model: model, plan: plan, rows: pending)
    }.onChange(of: expanded) { _, value in model.reviewingCreative = value }
      .onDisappear { model.reviewingCreative = false }
  }
}

private struct ReviewPlan: View {
  struct Shot: Identifiable {
    let id: String
    let action: CreativeAction
    var args: [String: Any]? { action.arguments(action.agentEntries ?? [:]) }
    var text: String {
      if let payload = action.proposalText { return payload }
      return action.fields.compactMap { f in action.agentEntries?[f.name].map { f.name + " · " + $0 } }.joined(separator: "\n")
    }
  }
  struct Quote: Decodable {
    let state: String
    let credits, expires: Int?
    let approvalId, error, priceKind: String?
  }
  @Bindable var model: Model
  let plan: String
  @State var rows: [Request]
  @State private var shots: [Shot] = []
  @State private var prices: [String: Quote] = [:]
  @State private var busy = false
  @State private var problem: String?
  @Environment(\.dismiss) private var dismiss

  private var current: Bool {
    Set(model.open.filter { $0.planId == plan }.map(\.id)) == Set(rows.map(\.id))
  }
  private var canQuote: Bool {
    shots.count == rows.count && shots.count > 1 && Set(shots.map { $0.action.account }).count == 1
      && shots.allSatisfy { $0.action.videoQuote == true && $0.args != nil && $0.action.program == nil }
  }
  private var total: Int? {
    guard canQuote, prices.count == shots.count else { return nil }
    var sum = 0
    for shot in shots {
      guard let value = prices[shot.id]?.credits, value >= 0, sum <= Int.max - value else { return nil }
      sum += value
    }
    return sum
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 14) {
      Text("Review \(rows.count) requests for \(rows.first?.app.name ?? "your editor")").font(.headline)
      shotList
      priceSummary
      controls
    }.padding(22).frame(width: 580, height: 560)
      .interactiveDismissDisabled(busy)
      .task { await loadShots() }
  }

  private var shotList: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 12) {
        ForEach(shots) { shot in
          let label = model.accounts.first { $0.id == shot.action.account }?.label ?? "Disconnected"
          Text(verbatim: [label, shot.action.name, String(shot.id.prefix(6))].joined(separator: " · ")).font(.headline)
          Text(verbatim: shot.text).textSelection(.enabled)
          if let price = prices[shot.id]?.credits { Text("\(price) Dreamina credits").bold() }
          Divider()
        }
      }.frame(maxWidth: .infinity, alignment: .leading)
    }
  }

  @ViewBuilder private var priceSummary: some View {
    if let problem { Text(problem).foregroundStyle(.red).textSelection(.enabled) }
    else if !current { Text("This plan changed. Close it and review the remaining requests.") }
    else if let total {
      Text("Estimated total · \(total) Dreamina credits").bold()
      Text("Hub rechecks each estimate and skips that video if it changes. Dreamina sets the final charge, even if a download fails.")
    } else if canQuote {
      Text("Getting prices on new Dreamina canvases. You can review the total before rendering.")
    } else if !shots.isEmpty {
      Text("Review these requests individually. A combined price is only available for Dreamina videos on the same account.")
    }
  }

  private var controls: some View {
    HStack {
      Button("Close") { dismiss() }.keyboardShortcut(.cancelAction).disabled(busy)
      Spacer()
      if busy { ProgressView().controlSize(.small) }
      if canQuote && current && problem == nil {
        if total != nil {
          Button("Render \(shots.count) videos") {
            busy = true
            Task { await submit() }
          }.buttonStyle(StudioAction(primary: true)).disabled(busy)
        } else {
          ProgressView("Getting prices…").controlSize(.small)
        }
      }
    }
  }

  private func loadShots() async {
    do {
      var loaded: [Shot] = []
      for row in rows {
        let reply: CreativeResponse = try await model.broker.call("servers.actions", ["id": row.id])
        guard reply.actions.count == 1, let action = reply.actions.first, action.agentEntries != nil else {
          problem = "A tool or permission changed. Refresh the plan in the editor."
          return
        }
        loaded.append(Shot(id: row.id, action: action))
      }
      shots = loaded
      if canQuote && current { await quote() }
    } catch { problem = error.localizedDescription }
  }

  private func quote() async {
    do {
      for shot in shots {
        guard let args = shot.args else { return }
        while current && !Task.isCancelled {
          let price: Quote = try await model.broker.call("servers.quote", [
            "id": shot.id, "token": shot.action.token, "account": shot.action.account, "consent": "quote", "args": args,
          ])
          if price.state == "pricing" { try await Task.sleep(for: .seconds(1)); continue }
          guard price.state == "quoted", price.priceKind == "estimate", price.approvalId != nil, let cost = price.credits, cost >= 0 else {
            problem = price.error == "OUTCOME_UNKNOWN"
              ? HubFailure(code: "OUTCOME_UNKNOWN").localizedDescription
              : "Unable to estimate the plan (\(price.error ?? "unknown")). Hub stopped before rendering."
            return
          }
          prices[shot.id] = price
          break
        }
      }
    } catch { if !Task.isCancelled { problem = error.localizedDescription } }
  }
  private func submit() async {
    defer { busy = false }
    guard current, total != nil, prices.values.allSatisfy({ Double($0.expires ?? 0) > Date().timeIntervalSince1970 * 1000 }) else {
      problem = "The plan changed or a price expired. Review it again before rendering."
      return
    }
    model.submitting = true
    defer { model.submitting = false }
    var count = 0
    do {
      for shot in shots {
        guard let args = shot.args, let approval = prices[shot.id]?.approvalId else { throw HubFailure(code: "QUOTE_REQUIRED") }
        let output: Output = try await model.broker.call("servers.create", [
          "id": shot.id, "account": shot.action.account, "token": shot.action.token,
          "consent": "once", "approvalId": approval, "priceKind": "estimate", "args": args,
        ])
        guard output.jobId != nil else { throw HubFailure(code: "OUTCOME_UNKNOWN") }
        count += 1
      }
      model.completion = "Queued \(count) Dreamina videos. Follow progress in Activity."
      model.requestID = nil
    } catch {
      model.error = "Hub confirmed \(count) of \(shots.count) jobs before stopping. Check Activity and Dreamina history before retrying. " + error.localizedDescription
    }
    dismiss()
    await model.refresh()
  }
}
