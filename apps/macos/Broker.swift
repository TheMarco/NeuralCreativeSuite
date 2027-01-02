import Foundation
import NeuralHubC

struct HubFailure: LocalizedError {
  let code: String
  var errorDescription: String? {
    switch code {
    case "INVALID_RELEASE": return "Hub couldn’t verify the signed release. Check for updates again."
    case "DOWNLOAD_UNAVAILABLE": return "Couldn’t download the installer. Check your network and try again."
    case "STORAGE_UNAVAILABLE": return "Hub couldn’t save the file. Check your disk space and permissions."
    case "HELP_TERMS": return "The model license changed. Review the terms again."
    case "HELP_RECONFIRM": return "Editor access changed. Check the list before removing the model."
    case "HELP_BUSY": return "A model change is already in progress. Try again when it finishes."
    case "HELP_UNAVAILABLE": return "The model source or helper is unavailable. Check the installation and try again."
    case "EDITOR_MISSING":
      return
        "Install this editor with its Neural Hub installer, then try again."
    case "EDITOR_CHANGED":
      return "The editor changed. Run its installer again before opening it from Hub."
    case "OFFLINE": return "Enable network access in Hub before connecting."
    case "UNREACHABLE":
      return
        "Hub couldn’t reach this server. Check the address, network and server status, then try again."
    case "ENDPOINT_MISSING":
      return
        "The server didn’t recognize this MCP address. Check the provider’s current setup instructions."
    case "AUTH_REQUIRED":
      return
        "The server requires sign-in or rejected this credential. Sign in again or try another supported method."
    case "VAULT_LOCKED":
      return "Unlock your login keychain and reopen Hub to save this sign-in."
    case "INVALID_KEY":
      return "Enter the key or token by itself, without spaces or an authorization prefix."
    case "INVALID_LABEL": return "Enter a short name for this connection, up to 60 characters."
    case "SCOPE_REQUIRED":
      return
        "The service refused access. Choose Reconnect to review permissions and check your workspace access."
    case "OAUTH_SCOPE_MISMATCH":
      return
        "The service returned different permissions than Hub requested. Hub didn’t save the connection. Try signing in again or choose another sign-in method."
    case "OAUTH_METADATA":
      return
        "Hub couldn’t verify this provider’s sign-in settings. Check the provider’s setup page or select another method."
    case "SIGN_IN_TIMEOUT": return "Sign-in expired. Try again to get a new sign-in request."
    case "SIGN_IN_DENIED":
      return "Sign-in was canceled or the response couldn’t be verified. Please start again."
    case "BROWSER_UNAVAILABLE":
      return "Hub couldn’t open the verified sign-in page. Check the default browser and try again."
    case "CALLBACK_UNAVAILABLE":
      return "Hub couldn’t listen for the sign-in reply. Check local network permissions."
    case "CLIENT_ID_REQUIRED":
      return
        "Hub couldn’t start browser sign-in with this service. Try again later or choose another available sign-in method."
    case "UNSAFE_ADDRESS":
      return
        "Enter a public HTTPS URL or a loopback address on this Mac. Remove any username, password, query or fragment."
    case "REDIRECT_BLOCKED":
      return "The server redirected Hub. For safety, enter the exact final MCP URL."
    case "LOCAL_APPROVAL": return "Review and approve this local connection before continuing."
    case "PROGRAM_CHANGED":
      return "This program changed since your review. Select it again to check its identity."
    case "UNTRUSTED_PROGRAM":
      return
        "Choose an installed native executable. Shells, scripts, installers and interpreters can’t be launched here."
    case "PROGRAM_FAILED":
      return
        "The program couldn’t start or closed early. Confirm this is a standalone MCP executable and check its arguments."
    case "UNSAFE_ARGUMENT":
      return
        "Use simple arguments, one per line. Keep commands, secrets and credentials out of the arguments."
    case "SERVICE_DOWN": return "The service reported an outage. Try connecting again later."
    case "MCP_VERSION": return "Hub and this server couldn’t agree on an MCP version."
    case "NOT_MCP":
      return
        "This address didn’t return a valid MCP response. Use the server’s MCP endpoint, not its website."
    case "NO_TOOLS":
      return "This server didn’t advertise a tool directory. Check the server type and account."
    case "INTERACTION_REQUIRED":
      return "The server requested an unsupported interaction. No tool was run."
    case "DIRECTORY_CHANGED": return "The list changed during the check. Please check again."
    case "CONNECTION_EXPIRED":
      return "The session ended. Close this window and reconnect from Connections."
    case "CONNECTION_BUSY":
      return "Another connection is being checked. Let it finish or cancel it first."
    case "QUOTA_EXCEEDED":
      return "Hub reached a limit on the number of connections, tools or response size."
    case "PROVIDER_ERROR":
      return "The provider rejected this request. Check its status and account permissions."
    case "GRANT_REQUIRED": return "This editor needs access. Review Connections."
    case "ALREADY_RECEIVED": return "OVP Studio has already imported this media."
    case "LEASE_EXPIRED": return "This request expired. Open a new request from the editor."
    case "TOOL_MISSING": return "No match in this collection. Choose a different search."
    case "INVALID_PARAMS": return "Check the color, search term or numeric range."
    case "CONFLICT": return "This item changed. Refresh before continuing."
    case "RATE_LIMITED": return "The service is busy. Wait before making another request."
    case "SCHEMA_CHANGED":
      return "This tool changed. Check the connection again and refresh the editor’s list of tools."
    case "USE_DREAMINA_PROFILE": return "Choose Dreamina in Connections to use its pricing and approval controls."
    case "REFERENCE_EXPIRED": return "This result is no longer available in this document. Check the provider’s history before generating again."
    case "QUOTE_EXPIRED", "QUOTE_REQUIRED": return "Review a current provider quote before rendering."
    case "QUOTE_CHANGED": return "The estimate changed. Hub stopped the request. Review a new estimate before generating."
    case "QUOTE_MISMATCH", "UNVERIFIED_QUOTE": return "Hub couldn’t verify the estimate for these settings. Check the provider’s history before trying again."
    case "DREAMINA_REJECTED": return "Dreamina declined the request. Check the account, model and settings. See Connections for diagnostics."
    case "PROVIDER_TIMEOUT": return "The provider did not respond in time. Check its history before trying again."
    case "OUTCOME_UNKNOWN": return "The provider may have processed this request. Check its history before trying again to avoid a second charge."
    case "INVALID_ARTIFACT", "UNSUPPORTED_OUTPUT", "RESULT_UNAVAILABLE":
      return "The provider didn’t return a supported file. Check its history for a pending result before running again."
    case "PEER_DENIED", "HUB_TRANSLOCATED":
      if code == "HUB_TRANSLOCATED" || Bundle.main.bundleURL.pathComponents.contains("AppTranslocation") {
        return "macOS opened Hub from a temporary location. Quit Hub, run the latest Install Neural Hub, then choose Open Neural Hub. Your projects and settings stay in place."
      }
      return "Hub couldn’t verify this copy. Quit the suite, then open Neural Hub from the Neural Creative Suite folder in Applications. If you installed for yourself, use Home → Applications."
    default: return "Neural Hub couldn’t complete this request (\(code))."
    }
  }
}

private final class Pending {
  let reply: CheckedContinuation<Data, Error>
  init(_ reply: CheckedContinuation<Data, Error>) { self.reply = reply }
}

private func received(_ opaque: UnsafeMutableRawPointer?, _ buffer: HubBuffer) {
  defer { hub_buffer_free(buffer) }
  guard let opaque else { return }
  let pending = Unmanaged<Pending>.fromOpaque(opaque).takeRetainedValue()
  guard let bytes = buffer.data else {
    pending.reply.resume(throwing: HubFailure(code: "HUB_UNAVAILABLE"))
    return
  }
  pending.reply.resume(returning: Data(bytes: bytes, count: buffer.len))
}

private struct Response<T: Decodable>: Decodable {
  let error: String?
  let result: T?
}
struct Ack: Decodable {}

// The serial C worker owns the socket. No blocking read or close on the UI thread.
@MainActor final class Broker {
  private let handle = hub_client_open()!
  private var serial: UInt64 = 0
  deinit {
    let pointer = UInt(bitPattern: handle)
    DispatchQueue.global().async { hub_client_close(OpaquePointer(bitPattern: pointer)) }
  }
  func call<T: Decodable>(_ method: String, _ params: [String: Any] = [:], as: T.Type = T.self)
    async throws -> T
  {
    let request = try JSONSerialization.data(withJSONObject: ["method": method, "params": params])
    serial += 1
    let number = serial
    let data: Data = try await withCheckedThrowingContinuation { continuation in
      let pending = Unmanaged.passRetained(Pending(continuation))
      let queued = request.withUnsafeBytes {
        hub_client_request(
          handle, number, $0.bindMemory(to: UInt8.self).baseAddress, $0.count, received,
          pending.toOpaque())
      }
      if !queued {
        pending.release()
        continuation.resume(throwing: HubFailure(code: "QUOTA_EXCEEDED"))
      }
    }
    let response = try JSONDecoder().decode(Response<T>.self, from: data)
    guard let result = response.result else {
      throw HubFailure(code: response.error ?? "INVALID_RESPONSE")
    }
    return result
  }
}
