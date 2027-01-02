import Foundation
import NeuralHub
import NeuralHubC

// Run with scripts/check-intake-macos.sh. No editor project or provider login is needed.
@main struct CheckIntake {
  static func main() async throws {
    if let editor = CommandLine.arguments.dropFirst().first {
      // Only the disposable editor receiver is enrolled for the cross-repo test.
      // Forward the same three C functions the editor installs in its native process.
      if editor == "mcp-test" {
        precondition(ProcessInfo.processInfo.environment["NEURAL_HUB_DEV_ROOT"] != nil)
        let data = FileHandle.standardInput.readDataToEndOfFile()
        if let check = try JSONSerialization.jsonObject(with: data) as? [String: Any],
           let id = check["validate"] as? String {
          let ok = (check["receipt"] as? String).map { hub_intake(id, $0) } ?? hub_intake(id, nil)
          print(ok)
        } else {
          guard let raw = hub_agent_call(String(decoding: data, as: UTF8.self)) else { fatalError() }
          defer { hub_string_free(raw) }
          print(String(cString: raw))
        }
        return
      }
      let kind = ["chroma":"image.png.v1", "vektor":"svg.v1", "ovp":"video.mp4.v1", "audacity":"audio.wav.v1"][editor]!
      let item: (id: String, file: URL?)
      let info: [String:Any]
      if CommandLine.arguments.last == "agent" {
        let context = "fixture-\(editor)"
        func invoke(_ name: String, _ args: [String:Any] = [:]) async throws -> [String:Any] {
          try await NeuralHub.agentCall(name: name, arguments: args, context: context)
        }
        precondition(NeuralHub.agentTools.count == 9)
        var providers = [[String:Any]]()
        for _ in 0..<100 {
          if let found = try? await invoke("hub_list_providers")["providers"] as? [[String:Any]], !found.isEmpty {
            providers = found
            break
          }
          try await Task.sleep(nanoseconds: 80_000_000)
        }
        precondition(providers.count == 1)
        let tools = try await invoke("hub_list_tools",["providerId":providers[0]["providerId"]!])["tools"] as! [[String:Any]]
        let tool = tools.first { $0["kind"] as? String == kind }!["toolId"] as! String
        let schema = try await invoke("hub_get_tool_schema",["toolId":tool])
        precondition(schema["inputSchema"] != nil)
        let job = try await invoke("hub_execute_tool",["requestId": UUID().uuidString, "toolId":tool, "arguments":["prompt":"offline test"]])
        precondition(job["state"] as? String == "awaitingApproval")
        let id = job["jobId"] as! String
        for _ in 0..<400 {
          let status = try await invoke("hub_job_status",["jobId":id])
          if status["state"] as? String == "ready" { break }
          try await Task.sleep(nanoseconds: 80_000_000)
        }
        let result = try await invoke("hub_import_result",["jobId":id])
        precondition(result["id"] as? String == id)
        item = (id, (result["path"] as? String).map { URL(fileURLWithPath:$0) })
        info = result["output"] as! [String:Any]
      } else {
        let result = try await NeuralHub.create([kind], existing: true)
        item = (result.id, result.file)
        info = try JSONSerialization.jsonObject(with: result.output) as! [String:Any]
      }
      precondition(info["kind"] as? String == kind)
      if editor == "vektor" {
        precondition((info["svg"] as? String)?.contains("<circle") == true && item.file == nil)
      } else {
        let data = try Data(contentsOf: item.file!)
        switch editor {
        case "chroma": precondition(data.starts(with: [137, 80, 78, 71]))
        case "audacity": precondition(data.starts(with: Data("RIFF".utf8)))
        case "ovp":
          precondition(item.file!.pathExtension == "mp4" && data[4..<8] == Data("ftyp".utf8))
          let valid = await NeuralHub.validateImport(item.id)
          let recorded = await NeuralHub.recordImport(item.id, transaction: "test-video")
          precondition(valid && recorded)
        default: fatalError()
        }
      }
      print("Verified \(CommandLine.arguments.last == "agent" ? "agent" : "manual") intake for \(editor) · \(kind)")
      return
    }
    for manual in HubManual.allCases {
      guard let url = await manual.localURL() else { fatalError("Missing manual for \(manual)") }
      let topic = manual == .hub ? "hub" : "\(manual.rawValue)/manual"
      let actual = try String(contentsOf: url, encoding: .utf8)
      precondition(actual == topic + "\n")
    }
    print("Found all five offline manuals in the registered Hub")
    let result = try await NeuralHub.create(["audio.wav.v1"], existing: true)
    guard let file = result.file,
      let root = ProcessInfo.processInfo.environment["NEURAL_HUB_DEV_ROOT"]
    else { fatalError("Missing isolated media") }
    let expected = URL(fileURLWithPath: root)
      .appendingPathComponent("inboxes/ovp/\(result.id)/Reference Tone.wav")
    precondition(file.resolvingSymlinksInPath() == expected.resolvingSymlinksInPath())
    let wav = try Data(contentsOf: file)
    precondition(wav.count == 96044 && wav.prefix(4) == Data("RIFF".utf8))
    let before = await NeuralHub.validateImport(result.id)
    precondition(before)
    try Data(wav.dropLast()).write(to: file, options: .atomic)
    let altered = await NeuralHub.validateImport(result.id)
    precondition(!altered)
    try wav.write(to: file, options: .atomic)
    let restored = await NeuralHub.validateImport(result.id)
    precondition(restored)
    let transaction = UUID().uuidString
    let recorded = await NeuralHub.recordImport(result.id, transaction: transaction)
    let replay = await NeuralHub.recordImport(result.id, transaction: transaction)
    let conflict = await NeuralHub.recordImport(result.id, transaction: UUID().uuidString)
    let after = await NeuralHub.validateImport(result.id)
    precondition(recorded && replay && !conflict && !after)
    do {
      _ = try await NeuralHub.create(["audio.wav.v1"], existing: true)
      fatalError("Accepted offer was redelivered")
    } catch let error as NSError {
      precondition(
        error.domain == "NeuralHub"
          && error.localizedDescription == "No media is waiting for this editor.")
    }
    print(
      "Swift intake passed · 48,000 samples, modified file rejected, one matching receipt, no redelivery"
    )
  }
}
