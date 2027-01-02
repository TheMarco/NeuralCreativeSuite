// Shared by the isolated Chroma and Audacity test receivers.
import Foundation

@MainActor enum AgentFixture {
    typealias JSON = [String: Any]
    static func receive(kind: String, call: (String, JSON) async throws -> JSON) async throws -> JSON {
        precondition(ProcessInfo.processInfo.environment["NEURAL_HUB_DEV_ROOT"] != nil)
        var provider: String?
        for _ in 0..<90 {
            if let list = try? await call("hub_list_providers", [:])["providers"] as? [JSON],
               let id = list.first?["providerId"] as? String { provider = id; break }
            try await Task.sleep(for: .milliseconds(100))
        }
        guard let provider else { throw CocoaError(.fileNoSuchFile) }
        let tools = try await call("hub_list_tools", ["providerId": provider])["tools"] as! [JSON]
        let tool = tools.first { $0["kind"] as? String == kind }!["toolId"] as! String
        let schema = try await call("hub_get_tool_schema", ["toolId": tool])
        precondition(schema["inputSchema"] != nil)
        let item: JSON = ["toolId": tool, "arguments": ["prompt": "withdraw this proposal"]]
        let plan = try await call("hub_prepare_plan", ["requestId": UUID().uuidString, "items": [item, item]])
        let drafts = plan["jobs"] as! [JSON]
        precondition(drafts.count == 2)
        for row in drafts {
            let result = try await call("hub_cancel_job", ["jobId": row["jobId"] as! String])
            precondition(result["state"] as? String == "cancelled")
        }
        let job = try await call("hub_execute_tool", ["toolId": tool, "requestId": UUID().uuidString,
                                                       "arguments": ["prompt": "offline test"]])
        precondition(job["state"] as? String == "awaitingApproval")
        let id = job["jobId"] as! String
        let recent = try await call("hub_list_jobs", [:])["jobs"] as! [JSON]
        precondition(recent.contains { ($0["jobId"] as? String) == id && ($0["step"] as? String) == "generate" })
        for _ in 0..<300 {
            if try await call("hub_job_status", ["jobId": id])["state"] as? String == "ready" {
                return try await call("hub_import_result", ["jobId": id])
            }
            try await Task.sleep(for: .milliseconds(100))
        }
        throw CocoaError(.fileReadUnknown)
    }
}
