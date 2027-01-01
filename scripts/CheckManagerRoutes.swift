// Replay incoming editor messages without starting an editor or making a network request.
import Foundation

@main struct CheckManagerRoutes {
  static func snapshot(_ ids: [String], help: Editor? = nil, access: Editor? = nil) -> Snapshot {
    Snapshot(
      manageAccess: access, manageHelp: help, offline: true, catalog: [], connections: [],
      requests: ids.map { Request(id: $0, state: "open", app: .chroma, kinds: ["svg.v1"]) },
      jobs: [])
  }

  @MainActor static func main() async throws {
    let manager = Model()
    let unchanged = snapshot(["early"])
    precondition(manager.receive(snapshot(["early"], help: .ovp)))
    precondition(!manager.receive(unchanged))
    precondition(manager.page == .localHelp && manager.open.count == 1 && manager.requestID == nil)
    precondition(manager.receive(snapshot(["early", "late"])))
    precondition(manager.requestID == "late" && manager.page == .discover)

    let browserProvider = Provider(
      id: "audio.elevenlabs", name: "ElevenLabs", address: "", category: "", guide: "",
      keys: nil, issuer: nil, modes: ["oauth", "token"])
    let flow = SetupFlow(model: manager, route: SetupRoute(provider: browserProvider))
    precondition(flow.primaryTitle == "Sign In with Browser" && !flow.manual)
    flow.manual = true
    flow.clientID = "example"
    flow.stage = "registration"
    flow.stop()
    precondition(!flow.manual && flow.clientID.isEmpty && !flow.working)
    let selected = Model()
    let pair = snapshot(["early", "late"])
    precondition(selected.receive(unchanged) && !selected.receive(pair))
    selected.go(.discover)
    selected.choose(Operation.all[0])
    selected.query = "unfinished"
    precondition(!selected.receive(pair))
    precondition(selected.requestID == nil && selected.composing && selected.query == "unfinished")
    selected.go(.discover)
    precondition(!selected.receive(pair) && selected.requestID == nil)
    let closed = Model()
    precondition(closed.receive(unchanged) && !closed.receive(pair))
    precondition(!closed.receive(snapshot(["late"])) && !closed.receive(snapshot(["late"])))
    precondition(closed.requestID == nil && closed.open.count == 1)

    // An installer check started in Apps. Its review becomes ready after the
    // user has left that page and opened the local model license.
    let other = Model()
    other.go(.apps)
    other.go(.localHelp)
    other.reviewingHelp = true
    let version = try SuiteVersion("1.0", "1")
    let hub = Payload(product: .hub, version: "1.0", build: "1", archiveSHA256: "", binaries: [:], authorizations: nil)
    let editor = Payload(product: .ovp, version: "1.0", build: "1", archiveSHA256: "", binaries: [:], authorizations: nil)
    let installer = SuiteInstaller(
      url: FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".app"),
      package: Package(format: 1, channel: "development", hubProtocol: "1.0", hub: hub, editor: editor),
      version: version, hubVersion: version, minimum: "14", executableHash: "")
    other.apps.review = .init(installer: installer, installed: nil, newLocation: nil)
    precondition(other.modalPresented && other.installerReview == nil)
    precondition(!other.receive(snapshot(["early"], access: .vektor)))
    other.reviewingHelp = false
    precondition(other.page == .localHelp && other.installerReview?.id == .ovp)
    precondition(!other.receive(unchanged))
    other.installerReview = nil
    precondition(!other.modalPresented && other.receive(unchanged))
    precondition(!other.receive(unchanged))
    precondition(other.page == .connections && other.accessEditor == .vektor)
    precondition(other.requestID == nil && other.open.count == 1)

    // Without an explicit route, a request held behind a sheet still surfaces.
    let deferred = Model()
    deferred.showHelp = true
    precondition(!deferred.receive(unchanged))
    deferred.showHelp = false
    precondition(deferred.receive(unchanged) && deferred.requestID == "early")
    let confirm = Model()
    confirm.go(.localHelp)
    let review = ManageApps.Review(installer: installer, installed: nil, newLocation: nil)
    confirm.apps.review = review
    confirm.confirmInstall(review)
    precondition(confirm.page == .apps && !confirm.modalPresented)
    for _ in 0..<300 where confirm.apps.installing != nil {
      try await Task.sleep(for: .milliseconds(50))
    }
    precondition(confirm.apps.problem && confirm.apps.message != nil && confirm.page == .apps)
    print("Help and access routing, deferred creation, active work and failed installation passed")
  }
}
