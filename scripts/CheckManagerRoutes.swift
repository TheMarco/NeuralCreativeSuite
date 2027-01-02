// Replay incoming editor messages without starting an editor or making a network request.
import Foundation

@main struct CheckManagerRoutes {
  static func snapshot(_ ids: [String], help: Editor? = nil, access: Editor? = nil) -> Snapshot {
    Snapshot(
      manageAccess: access, manageHelp: help, offline: true, catalog: [], connections: [],
      requests: ids.map { Request(agent: nil, id: $0, state: "open", app: .chroma, kinds: ["svg.v1"]) },
      jobs: [])
  }

  @MainActor static func checkUpdates(_ kit: SuiteInstaller) async throws {
    let suite = "studio.neural.hub.tests." + UUID().uuidString
    let defaults = UserDefaults(suiteName: suite)!
    defer { defaults.removePersistentDomain(forName: suite) }
    var requests = 0
    let apps = ManageApps(defaults: defaults) {
      requests += 1
      throw SetupError("Simulated outage")
    }
    let settings = apps.reminders
    let now = Date()
    precondition(settings.due(online: false, now: now))
    await apps.refresh(online: false, automatic: true)
    precondition(requests == 0 && !settings.due(online: false))
    apps.setNetworkAccess(true)
    await apps.refresh(online: true, automatic: true)
    await apps.refresh(online: true, automatic: true)
    precondition(requests == 1 && !apps.problem && apps.message == nil)
    precondition(settings.due(online: true, now: now.addingTimeInterval(16 * 60)))
    settings.checked(online: true, now: now)
    precondition(!settings.due(online: true, now: now.addingTimeInterval(21_599)))
    precondition(settings.due(online: true, now: now.addingTimeInterval(21_600)))
    apps.setNetworkAccess(false)
    apps.setNetworkAccess(true)
    precondition(settings.due(online: true, now: now))
    apps.setNetworkAccess(false)
    await apps.refresh(online: true)
    precondition(apps.problem && requests == 1)
    apps.setNetworkAccess(true)
    settings.enabled = false
    precondition(!UpdateReminders(defaults: defaults).enabled)
    await apps.refresh(online: true, automatic: true)
    precondition(requests == 1)
    await apps.refresh(online: true)
    precondition(requests == 2 && apps.problem)
    settings.enabled = true

    let current = try SuiteVersion("0.2.0", "9")
    let entry = LibraryEntry(product: .hub, installed: current)
    let local = LibraryEntry(product: .ovp, installed: current, installer: kit)
    let uninstalled = LibraryEntry(product: .chroma)
    func release(_ build: String, minimum: String = "14") -> PublishedApps.Release {
      .init(product: .hub, version: "0.2.0", build: build, minimumMacOS: minimum,
        architecture: "arm64", tag: "v1", hubVersion: "0.2.0", hubBuild: build, bytes: 1,
        sha256: nil, proof: "fixture")
    }
    func offers(_ build: String, minimum: String = "14") -> [UpdateOffer] {
      UpdateOffer.available(in: [entry, local, uninstalled],
        published: [.hub: release(build, minimum: minimum), .chroma: release("10")],
        distribution: true)
    }
    precondition(offers("9").map(\.product) == [.ovp])
    precondition(offers("8").map(\.product) == [.ovp])
    precondition(offers("10", minimum: "99").map(\.product) == [.ovp])
    let newer = offers("10")
    precondition(newer.map(\.product) == [.hub, .ovp] && newer[0].title.contains("build 10"))
    precondition(UpdateOffer.available(in: [entry], published: [.hub: release("10")],
      distribution: false).isEmpty)
    settings.remindTomorrow(newer, now: now)
    let reopened = UpdateReminders(defaults: defaults)
    precondition(reopened.visible(newer, now: now).isEmpty)
    let fallback = UpdateOffer(product: .hub, version: current, installed: try SuiteVersion("0.2.0", "8"))
    precondition(reopened.visible([fallback], now: now).isEmpty)
    precondition(reopened.visible(offers("11"), now: now).map(\.product) == [.hub])
    precondition(reopened.visible(newer, now: now.addingTimeInterval(26 * 3600)) == newer)
    // A delayed automatic reply must not block an explicit check or replace it.
    var resume: CheckedContinuation<Void, Never>?
    var scans = 0
    // This test executable isn't an enrolled app bundle.
    let absent = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".app")
    let overlapping = ManageApps(hub: absent, defaults: defaults) {
      scans += 1
      if scans == 1 {
        await withCheckedContinuation { resume = $0 }
        return PublishedApps(format: 1, hubProtocol: "1.0", releases: [release("10")])
      }
      return PublishedApps(format: 1, hubProtocol: "1.0", releases: [])
    }
    overlapping.setNetworkAccess(true)
    let first = Task { await overlapping.refresh(online: true, automatic: true) }
    for _ in 0..<500 where resume == nil { try await Task.sleep(for: .milliseconds(10)) }
    precondition(resume != nil && !overlapping.busy)
    await overlapping.refresh(online: true)
    resume?.resume()
    await first.value
    precondition(scans == 2 && overlapping.published.isEmpty)
    precondition(!overlapping.problem, overlapping.message ?? "Unexpected failure")
    print("Automatic update timing, offline checks, retry, builds and reminders passed")
  }

  @MainActor static func main() async throws {
    let proposal: [String: Any] = [
      "account": "test", "token": "test", "name": "start_job", "kind": "image.png.v1",
      "fields": [], "structured": true, "agentEntries": [:], "proposalText": #"{"options":{"steps":7}}"#,
    ]
    let structuredAction = try JSONDecoder().decode(CreativeAction.self, from: JSONSerialization.data(withJSONObject: proposal))
    let options = structuredAction.arguments(["json":"{}"])?["options"] as? [String: Int]
    precondition(options?["steps"] == 7, "Manager must preserve the original structured proposal")
    let request = try JSONDecoder().decode(Request.self, from: Data(#"{"id":"one","app":"ovp","kinds":["video.mp4.v1"],"agent":true,"state":"open","planId":"plan","step":"generate","toolName":"generate_video"}"#.utf8))
    precondition(request.planId == "plan" && request.agent == true && request.toolName == "generate_video")
    let action = try JSONDecoder().decode(CreativeAction.self, from: Data(#"{"account":"test","token":"abc","declared":false,"name":"generate_speech","kind":"audio.wav.v1","fields":[{"name":"text","type":"string","required":true,"choices":[]},{"name":"rate","type":"number","required":false,"choices":[]}]}"#.utf8))
    precondition(action.arguments([:]) == nil && action.arguments(["text": "x", "rate": "nan"]) == nil)
    precondition(action.arguments(["text": "hello", "rate":"1.5"])?["rate"] as? Double == 1.5)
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
    precondition(flow.remember && flow.canRemember)
    let custom = Provider(
      id: "custom.http", name: "Custom URL", address: "", category: "", guide: "",
      keys: nil, issuer: nil, modes: ["oauth", "none", "token"])
    let customFlow = SetupFlow(model: manager, route: SetupRoute(provider: custom))
    customFlow.address = "https://www.dreamina.com/mcp"
    precondition(customFlow.mode == "oauth" && customFlow.canRemember && !customFlow.local)
    customFlow.address = "http://127.0.0.1:4300"
    precondition(customFlow.local && !customFlow.canRemember)
    flow.manual = true
    flow.clientID = "example"
    flow.stage = "registration"
    flow.stop()
    precondition(!flow.manual && flow.clientID.isEmpty && !flow.working)
    let scenario = Provider(
      id: "chroma.scenario", name: "Scenario", address: "https://mcp.scenario.com/mcp",
      category: "", guide: "", keys: nil, issuer: nil, modes: ["oauth", "key", "token"])
    func previousAccount(_ error: String? = nil, expired: Bool = false, local: Bool = false)
      -> ServerAccount
    {
      ServerAccount(id: "work-id", provider: scenario.id, label: "Work", mode: "key",
        revision: "", host: nil, error: error, verified: 0, expires: nil, editorTools: nil, count: 0,
        expired: expired, local: local, legacy: false, remembered: true, saveFailed: false, checking: false, renewable: false)
    }
    let old = previousAccount()
    precondition(old.canRecheck && !old.canReconnect)
    let limited = previousAccount("RATE_LIMITED")
    precondition(limited.canRecheck && limited.canReconnect)
    for item in [previousAccount(expired: true), previousAccount(local: true)] {
      precondition(!item.canRecheck && item.canReconnect)
    }
    flow.select(scenario, replacing: old)
    precondition(flow.replacement == old.id && flow.mode == old.mode && flow.label == old.label)
    flow.select(scenario)
    precondition(flow.replacement == nil && flow.mode == "oauth" && !flow.needsPair)
    flow.mode = "key"
    flow.secret = "fixture-key"
    precondition(flow.needsPair && flow.enteredCredential == nil)
    flow.keySecret = "secret-value"
    precondition(flow.enteredCredential == "fixture-key:secret-value")
    flow.secret = "invalid:key"
    precondition(flow.enteredCredential == nil)
    flow.select(browserProvider)
    precondition(flow.secret.isEmpty && flow.keySecret.isEmpty && flow.enteredCredential == nil)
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
    try await checkUpdates(installer)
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
