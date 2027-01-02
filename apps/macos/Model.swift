import AppKit
import SwiftUI

enum Page: String, CaseIterable, Identifiable {
  case discover = "Discover"
  case connections = "Connections"
  case activity = "Activity"
  case settings = "Settings"
  case apps = "Apps"
  case localHelp = "Local AI"
  var id: String { rawValue }
  var symbol: String {
    switch self {
    case .apps: "square.stack.3d.up"
    case .discover: "square.grid.2x2"
    case .connections: "link"
    case .activity: "waveform.path.ecg"
    case .settings: "gearshape"
    case .localHelp: "cpu"
    }
  }
}
enum Editor: String, CaseIterable, Identifiable, Decodable {
  case chroma, vektor, audacity, ovp, manager
  var id: String { rawValue }
  var name: String {
    switch self {
    case .chroma: "NeuralChroma"
    case .vektor: "NeuralVektor"
    case .audacity: "Audacity Studio"
    case .ovp: "OVP Studio"
    case .manager: "Neural Hub"
    }
  }
  var symbol: String {
    switch self {
    case .chroma: "photo.on.rectangle"
    case .vektor: "point.topleft.down.to.point.bottomright.curvepath"
    case .audacity: "waveform"
    case .ovp: "film"
    case .manager: "circle.hexagongrid"
    }
  }
}
struct Listing: Identifiable, Decodable {
  let id, name, description, status, category: String
  let offline: Bool
  let operations: [String]
  let apps: [Editor]
}
struct Connection: Identifiable, Decodable {
  let id, name, state: String
  let apps, eligible, remembered: [Editor]
  let operation: String
  let epoch: Int
}
struct Job: Decodable, Identifiable {
  let jobId, state, operation: String
  let error, delivery: String?
  var providerCode: Int? = nil
  var toolName, step, planId: String?
  var parameter: String? = nil
  var additionalResults: Bool? = nil
  var statusLabel: String {
    if error == "DREAMINA_SUBMISSION_REJECTED" {
      let code = providerCode.map { " (code \($0))" } ?? ""
      let field = parameter == "clientRequestId" ? " Hub manages the request ID." : (parameter.map { " Field “\($0)”." } ?? "")
      return "Dreamina rejected the video submission\(code).\(field) Check Dreamina history before retrying."
    }
    if let error { return HubFailure(code: error).localizedDescription }
    if state == "outcome_unknown" { return "Outcome unknown · Check provider history" }
    if additionalResults == true && delivery == nil { return "First result ready · Check provider for more" }
    switch delivery {
    case "completed": return "Step completed"
    case "delivered": return "Imported in OVP Studio"
    case "offered": return "Waiting for OVP Studio"
    case "received": return "Received"
    case "imported": return "Imported"
    default: return state.capitalized
    }
  }
  let app: Editor
  let revision: Int
  var id: String { jobId }
}
struct Request: Identifiable, Decodable {
  let agent: Bool?
  var planId, step, toolName: String?
  let id, state: String
  let app: Editor
  let kinds: [String]
}
struct UnavailableSignIns: Decodable {
  let confirmation: String
  let count: Int
}
struct Snapshot: Decodable {
  var serverLost: UnavailableSignIns?
  var manageAccess: Editor?
  var manageHelp: Editor?
  var profiles: [Provider]?
  var servers: [ServerAccount]?
  var serverVaultLocked: Bool?
  var googleDisabled: Bool?
  let offline: Bool
  let catalog: [Listing]
  let connections: [Connection]
  let requests: [Request]
  let jobs: [Job]
  static let empty = Snapshot(offline: true, catalog: [], connections: [], requests: [], jobs: [])
}
struct Output: Decodable {
  var kind, message, jobId: String?
  var roles: [String: String]?
  var matches: [String]?
  var contrast: Double?
  var total: Int?
  var version, attribution, license: String?
}
struct JobResult: Decodable {
  let state: String
  let error: String?
  let output: Output?
}
struct Operation: Identifiable, Hashable {
  let id, name, kind, symbol: String
  let tint: Color
  var remote: Bool { ["palette.generate.v1", "icon.find.v1", "font.find.v1"].contains(id) }
  var color: Bool { kind == "paletteRoles.v1" || kind == "image.png.v1" }
  var audio: Bool { kind == "audio.wav.v1" }
  static let all: [Operation] = [
    .init(
      id: "icon.search.v1", name: "Lucide icons", kind: "svg.v1", symbol: "square.on.circle",
      tint: .mint),
    .init(
      id: "palette.local.v1", name: "Color palette", kind: "paletteRoles.v1",
      symbol: "swatchpalette.fill", tint: .orange),
    .init(
      id: "font.search.v1", name: "Font families", kind: "fontMatches.v1", symbol: "textformat",
      tint: .indigo),
    .init(
      id: "audio.tone.v1", name: "Reference tone", kind: "audio.wav.v1", symbol: "waveform",
      tint: .cyan),
    .init(
      id: "image.swatch.v1", name: "Color card", kind: "image.png.v1", symbol: "rectangle.fill",
      tint: .pink),
    .init(
      id: "palette.generate.v1", name: "Material colors", kind: "paletteRoles.v1",
      symbol: "paintpalette.fill", tint: .blue),
    .init(
      id: "font.find.v1", name: "Fonts by language", kind: "fontMatches.v1",
      symbol: "character.book.closed", tint: .blue),
    .init(
      id: "icon.find.v1", name: "Material Symbols", kind: "iconMatches.v1", symbol: "shapes",
      tint: .blue),
  ]
  static let deliveries: [Operation] = [
    .init(id: "mcp.image.v1", name: "Provider images", kind: "image.png.v1", symbol: "photo", tint: .pink),
    .init(id: "mcp.audio.v1", name: "Provider audio", kind: "audio.wav.v1", symbol: "waveform", tint: .cyan),
    .init(id: "mcp.video.v1", name: "Provider video", kind: "video.mp4.v1", symbol: "film", tint: .purple),
    .init(id: "mcp.vector.v1", name: "Provider vectors", kind: "svg.v1", symbol: "pencil.tip", tint: .mint),
  ]
  static func named(_ id: String) -> Operation? { (all + deliveries).first { $0.id == id } }
}
struct Submission: Identifiable {
  let id = UUID()
  let op: Operation
  let request: Request?
  let args: [String: Any]
  let summary: String
}
@MainActor @Observable final class Model {
  let broker = Broker()
  // A separate IPC session keeps update checks from delaying editor requests.
  let apps = ManageApps { try await Broker().call("updates.check", as: PublishedApps.self) }
  var serverSheet: SetupRoute?
  var showHelp = false
  var reviewingHelp = false
  var reviewingCreative = false
  private var otherReview: Bool {
    disclosure != nil || serverSheet != nil || showHelp || reviewingHelp || reviewingCreative
  }
  var modalPresented: Bool { otherReview || apps.review != nil }
  // A selected folder can finish loading after the user opens another page.
  // Keep the request at the window level and wait for any current sheet.
  var installerReview: ManageApps.Review? {
    get { otherReview ? nil : apps.review }
    set { apps.review = newValue }
  }
  private var pendingRoute: (Page,Editor?)?
  private var unseenRequests = Set<String>()
  var serverSearch = ""
  var snapshot = Snapshot.empty
  var page: Page = .connections
  var topic: Topic?
  var composing = false
  var completion: String?
  var accessEditor: Editor?
  var requestID: String?
  var operation = Operation.all[0]
  var query = "star"
  var seed = "#16697A"
  var search = ""
  var frequency = 440.0
  var duration = 1.0
  var result: Output?
  var error: String?
  var disclosure: Submission?
  var submitting = false
  var connected = false
  var diagnostics: String?
  private var refreshing = false
  init() {
    if apps.startWithApps { page = .apps }
  }
  func confirmInstall(_ review: ManageApps.Review) {
    // Return to the progress, cancellation and error controls synchronously,
    // even if verification fails before SwiftUI renders another frame.
    go(.apps)
    apps.confirm(review)
  }
  func checkForUpdates() {
    go(.apps)
    Task { await apps.refresh(online: !snapshot.offline) }
  }
  var open: [Request] { snapshot.requests.filter { $0.state == "open" } }
  var request: Request? { open.first { $0.id == requestID } }
  var choices: [Operation] {
    Operation.all.filter { op in
      if let request {
        guard request.kinds.contains(op.kind),
          snapshot.connections.contains(where: {
            $0.operation == op.id && $0.apps.contains(request.app)
          })
        else { return false }
      }
      return snapshot.catalog.contains { $0.operations.contains(op.id) }
    }
  }
  func go(_ destination: Page) {
    if destination == .connections {
      accessEditor = nil
      serverSearch = ""
    }
    if destination == .discover && !submitting { target(nil) }
    page = destination
  }
  func selectEditor(_ editor: Editor) {
    accessEditor = editor
    page = .connections
  }
  func choose(_ op: Operation) {
    composing = true
    completion = nil
    operation = op
    result = nil
    error = nil
    switch op.id {
    case "font.find.v1": query = "en_Latn"
    case "font.search.v1": query = "Inter"
    case "icon.find.v1": query = "home"
    default: query = "star"
    }
  }
  func target(_ r: Request?) {
    requestID = r?.id
    topic = nil
    completion = nil
    composing = false
    page = .discover
    search = ""
    result = nil
    error = nil
    // A saved account can reconnect after the editor request arrives. Keep
    // the chooser visible even if only one built-in tool is ready right now.
  }
  func refresh() async {
    guard !refreshing else { return }
    refreshing = true
    defer { refreshing = false }
    do {
      let next: Snapshot = try await broker.call("state.snapshot")
      if receive(next) { NSApp.activate(ignoringOtherApps: true) }
    } catch {
      connected = false
      apps.setNetworkAccess(false)
      self.error = error.localizedDescription
    }
  }
  // Return true only for a new request that needs the window brought forward.
  func receive(_ next: Snapshot) -> Bool {
    var activate = false
    let oldIDs = Set(open.map(\.id))
    snapshot = next
    connected = true
    apps.setNetworkAccess(!next.offline)
    let ids = Set(open.map(\.id))
    unseenRequests.formIntersection(ids)
    unseenRequests.formUnion(ids.subtracting(oldIDs))
    if next.manageHelp != nil { pendingRoute = (.localHelp, nil) }
    if let editor = next.manageAccess { pendingRoute = (.connections, editor) }
    if !modalPresented, !submitting, apps.installing == nil {
      // Defer arrivals only while a sheet or operation blocks navigation. Once
      // offered, every request stays available under Waiting for you. Never
      // replay a second arrival over work the user starts on the next poll.
      defer { unseenRequests.removeAll() }
      if let (destination, editor) = pendingRoute {
        pendingRoute = nil
        accessEditor = editor
        page = destination
        activate = true
      } else if request == nil, !composing || requestID != nil,
        let new = open.first(where: { unseenRequests.contains($0.id) })
      {
        target(new)
        activate = true
      }
    }
    if let requestID { unseenRequests.remove(requestID) }
    if request == nil, requestID != nil, !submitting {
      requestID = nil
      composing = false
    }
    return activate
  }
  func write(_ method: String, _ args: [String: Any]) async {
    do {
      let _: Ack = try await broker.call(method, args)
      error = nil
      await refresh()
    } catch { self.error = error.localizedDescription }
  }
  func prepare() {
    guard !submitting else { return }
    let args: [String: Any]
    let summary: String
    if operation.color {
      guard seed.range(of: "^#[0-9a-fA-F]{6}$", options: .regularExpression) != nil else {
        error = "Use a six-digit sRGB color, such as #16697A."
        return
      }
      args = ["seed": seed.uppercased()]
      summary = seed.uppercased()
    } else if operation.audio {
      args = ["duration": duration, "frequency": frequency]
      summary = "Reference tone"
    } else {
      args = ["query": query]
      summary = operation.id == "font.find.v1" ? "Web fonts · " + query : query
    }
    let s = Submission(op: operation, request: request, args: args, summary: summary)
    let approved =
      s.request.map { request in
        snapshot.connections.contains {
          $0.operation == s.op.id && $0.remembered.contains(request.app)
        }
      } ?? false
    if s.op.remote && !approved { disclosure = s } else { Task { await submit(s, consent: nil) } }
  }
  func trackDelivery(_ response: Output, to dest: Request) async {
    do {
        requestID = nil
        completion = "Preparing the result for " + dest.app.name + "…"
        if let job = response.jobId {
          for _ in 0..<120 {
            await refresh()
            if let current = snapshot.jobs.first(where: { $0.id == job }) {
              let status = current.state
              if status == "ready" {
                if current.delivery == "completed" { completion = "Step completed. The editor agent can use the result."; return }
                completion = "Ready to review in " + dest.app.name + "." + (current.additionalResults == true ? " Hub returned the first compatible file. Check the provider for additional results." : "")
                return
              }
              if !["queued", "dispatching", "running"].contains(status) {
                if current.error == "DREAMINA_SUBMISSION_REJECTED" {
                  completion = nil
                  error = current.statusLabel
                  return
                }
                throw HubFailure(code: current.error ?? (status == "outcome_unknown" ? "OUTCOME_UNKNOWN" : "REQUEST_ENDED"))
              }
            }
            try await Task.sleep(for: .milliseconds(400))
          }
        }
        completion = "Check Activity for progress."
    } catch {
      completion = nil
      self.error = error.localizedDescription
    }
  }
  func submit(_ s: Submission, consent: String?) async {
    guard !submitting else { return }
    submitting = true
    defer { submitting = false }
    disclosure = nil
    error = nil
    result = nil
    var params: [String: Any] = ["operation": s.op.id, "args": s.args]
    if let consent { params["consent"] = consent }
    do {
      if let dest = s.request {
        params["id"] = dest.id
        let response: Output = try await broker.call("composer.submit", params)
        await trackDelivery(response, to: dest)
      } else {
        let response: Output = try await broker.call("preview.run", params)
        if let job = response.jobId {
          for _ in 0..<120 {
            let status: JobResult = try await broker.call("jobs.get", ["jobId": job])
            if let out = status.output {
              result = out
              return
            }
            if !["queued", "dispatching", "running"].contains(status.state) {
              throw HubFailure(code: status.error ?? "REQUEST_ENDED")
            }
            try await Task.sleep(for: .milliseconds(400))
          }
          throw HubFailure(code: "PROVIDER_TIMEOUT")
        } else {
          result = response
        }
      }
    } catch {
      completion = nil
      self.error = error.localizedDescription
    }
  }
  func exportDiagnostics() async {
    struct Report: Decodable {
      let schema, jobs: Int
      let domain, protocolVersion: String
      enum CodingKeys: String, CodingKey {
        case schema, jobs, domain
        case protocolVersion = "protocol"
      }
    }
    do {
      let r: Report = try await broker.call("diagnostics.export")
      diagnostics =
        "Hub " + r.protocolVersion + " · " + r.domain + "\nStorage schema " + String(r.schema)
        + "\nJobs " + String(r.jobs)
    } catch { self.error = error.localizedDescription }
  }
}
