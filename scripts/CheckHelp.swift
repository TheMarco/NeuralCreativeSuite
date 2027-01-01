// Run only under scripts/check-help-macos.sh, against a disposable profile.
import Foundation
import NeuralHub
import NeuralHubC

@main
struct CheckHelp {
  struct Failure: Error { let description: String }

  static func check(_ success: Bool, _ message: String) throws {
    if !success { throw Failure(description: message) }
  }

  // Exercise the same begin/poll/cancel interface as the portable editor.
  static func call(_ action: [String: Any]) throws -> [String: Any] {
    let request = String(
      decoding: try JSONSerialization.data(withJSONObject: action), as: UTF8.self)
    guard let raw = hub_help(request) else { throw Failure(description: "No SDK reply") }
    defer { hub_string_free(raw) }
    let object = try JSONSerialization.jsonObject(with: Data(String(cString: raw).utf8))
    guard let value = object as? [String: Any], value["error"] == nil else {
      throw Failure(description: "Unexpected SDK failure")
    }
    return value
  }

  static func main() async throws {
    let role = URL(fileURLWithPath: CommandLine.arguments[0]).lastPathComponent
    guard let folder = ProcessInfo.processInfo.environment["NEURAL_HUB_DEV_ROOT"],
      FileManager.default.fileExists(atPath: folder + "/test-only")
    else { throw Failure(description: "Missing isolated development profile") }
    if role == "neural-manager" {
      struct Info: Decodable {
        var enabledApps: [String]
        let offline: Bool
      }
      let broker = Broker()
      let info: Info = try await broker.call("help.info")
      try check(
        info.offline && Set(info.enabledApps) == ["audacity", "vektor", "ovp", "chroma"],
        "Unexpected enabled editors")
      let _: Ack = try await broker.call("help.revoke", ["editor": "ovp"])
      let after: Info = try await broker.call("help.info")
      try check(Set(after.enabledApps) == ["audacity", "vektor", "chroma"], "Revocation leaked")
      print("Hub stayed offline and revoked only OVP Studio")
      return
    }
    let old = await HubHelpClient.status()
    if CommandLine.arguments.contains("--revoked") {
      try check(old?.enabled == false, "Revocation was not persisted")
      return
    }
    try check(old?.enabled == false && old?.ready == true, "Editor did not start in manual mode")
    let status = await HubHelpClient.setEnabled(true)
    try check(status?.enabled == true, "Opt-in failed")
    let question = "How do I change the inside color of a shape?"
    let candidates = ["Export a copy.", "Choose Fill to set its inside color."]
    if role == "ovp" {
      let submit: [String: Any] = [
        "action": "begin", "selection": ["question": question, "candidates": candidates],
      ]
      for _ in 0..<4 {
        let token = try call(submit)["ticket"] as! String
        try await Task.sleep(for: .milliseconds(275))
        try check(
          try call(["action": "poll", "ticket": token])["state"] as? String == "pending",
          "Expected outstanding question")
        try check(
          try call(["action": "cancel", "ticket": token])["state"] as? String == "cancelled",
          "Cancellation failed")
      }
      let input = HubHelpClient.Selection(question: question, candidates: candidates)
      for _ in 0..<3 {
        let previous = Task { await HubHelpClient.choose(input) }
        try await Task.sleep(for: .milliseconds(275))
        previous.cancel()
        let replacement = await HubHelpClient.choose(input)
        try check(replacement == 1, "Replacing a cancelled Swift Task lost the question")
        try check(await previous.value == nil, "A cancelled request delivered an answer")
      }
      let path = folder + "/questions.json"
      if FileManager.default.fileExists(atPath: path) {
        let questions = try JSONDecoder().decode([HubHelpClient.Selection].self,
          from: Data(contentsOf: URL(fileURLWithPath: path)))
        for (n, selection) in questions.enumerated() {
          guard let pick = await HubHelpClient.choose(selection),
            selection.candidates.indices.contains(pick) else {
            throw Failure(description: "Missing Studio highlight for question \(n)")
          }
        }
        print("Hub selected a validated passage for all \(questions.count) Studio requests")
      }
      print("Four native cancellations and three immediate Swift Task replacements passed")
    }
    let choice = await HubHelpClient.choose(.init(question: question, candidates: candidates))
    try check(choice == 1, "\(role) failed to select the right passage after cancellation")
    print("\(role) matched passage 2")
  }
}
