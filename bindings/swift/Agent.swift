import Foundation
import NeuralHubC

extension NeuralHub {
  public static var agentTools: [[String: Any]] {
    guard let raw = hub_agent_tools() else { return [] }
    defer { hub_string_free(raw) }
    return (try? JSONSerialization.jsonObject(with: Data(String(cString: raw).utf8))) as? [[String: Any]] ?? []
  }

  /// Supply a document-specific context, never the agent's own arguments.
  /// For hub_import_result the response is native-only. Return an editor receipt to MCP.
  @MainActor public static func agentCall(
    name: String, arguments: [String: Any], context: String
  ) async throws -> [String: Any] {
    let data = try JSONSerialization.data(withJSONObject: [
      "name": name, "arguments": arguments, "context": context
    ])
    let bytes: Data = try await Task.detached {
      guard let raw = hub_agent_call(String(decoding: data, as: UTF8.self)) else {
        throw CocoaError(.fileReadUnknown)
      }
      defer { hub_string_free(raw) }
      return Data(String(cString: raw).utf8)
    }.value
    guard let result = try JSONSerialization.jsonObject(with: bytes) as? [String: Any] else {
      throw CocoaError(.fileReadCorruptFile)
    }
    if let code = result["error"] as? String, result["state"] == nil {
      throw NSError(domain: "NeuralHub", code: 3, userInfo: [NSLocalizedDescriptionKey: code])
    }
    return result
  }
}
