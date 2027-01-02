import Foundation

// Exercise actual manager state with a real, local installer. Do not launch
// anything, sign into a provider or change a user's Hub profile.
@main struct CheckAppReviews {
  @MainActor static func main() throws {
    let folder = URL(fileURLWithPath: CommandLine.arguments[1]).resolvingSymlinksInPath()
    guard let kit = try SuiteInstaller.read(.hub, from: folder) else {
      throw SetupError("Missing the Hub installer for the review check.")
    }

    let model = Model()
    model.go(.apps)
    model.go(.settings)
    model.showHelp = true
    model.apps.review = .init(installer: kit, installed: nil, newLocation: nil)
    precondition(model.installerReview == nil && model.modalPresented)
    var connect = Snapshot.empty
    connect.manageAccess = .vektor
    precondition(!model.receive(connect))
    model.showHelp = false
    precondition(model.installerReview?.id == .hub && !model.receive(.empty))
    precondition(model.page == .settings && model.accessEditor == nil)
    model.installerReview = nil
    precondition(model.receive(.empty))
    precondition(model.page == .connections && model.accessEditor == .vektor)
    precondition(!model.receive(.empty) && !model.modalPresented)

    func requests(_ ids: [String]) -> Snapshot {
      Snapshot(
        offline: true, catalog: [], connections: [],
        requests: ids.map { Request(agent: nil, id: $0, state: "open", app: .chroma, kinds: ["svg.v1"]) },
        jobs: [])
    }
    model.apps.review = .init(installer: kit, installed: nil, newLocation: nil)
    precondition(!model.receive(requests(["removed"])))
    precondition(!model.receive(requests(["one", "two"])))
    model.installerReview = nil
    precondition(model.receive(requests(["one", "two"])) && model.requestID == "one")
    model.go(.discover)
    model.choose(Operation.all[0])
    model.query = "keep this draft"
    precondition(!model.receive(requests(["one", "two", "three"])))
    precondition(model.query == "keep this draft" && model.composing && model.requestID == nil)
    model.go(.discover)
    precondition(!model.receive(requests(["one", "two", "three"])) && model.open.count == 3)
    print("Installer confirmation survived navigation and deferred access without replaying prompts")
  }
}
