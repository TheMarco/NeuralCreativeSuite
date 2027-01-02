import AppKit
import SwiftUI

struct ProgramReview: Decodable {
  let path, digest: String
  let args: [String]
}
private struct AttemptID: Decodable { let attempt: String }
private struct ServerTools: Decodable {
  let account: ServerAccount
  let tools: [String]
  let matches: [String: [Editor]]?
}
struct PublicClientInfo: Decodable {
  let redirect_uris: [String]
}
private struct SetupProgress: Decodable {
  let phase: String
  let account: ServerAccount?
  let authorize, resource, issuer, login, scopes: String?
  let registration: PublicClientInfo?
  let cimd: Bool?
}

// A sheet owns one attempt. The callback listener, credentials and any child
// process belong to the authenticated broker channel. Never cache a key in defaults.
@MainActor @Observable final class SetupFlow {
  let model: Model
  let fromPicker: Bool
  var profile: Provider?
  var account: ServerAccount?
  private(set) var replacement: String?
  var label = ""
  var mode = ""
  var secret = ""
  var keySecret = ""
  var address = ""
  var path = ""
  var args = ""
  var approved = false
  var review: ProgramReview?
  var reviewResource = ""
  var reviewIssuer = ""
  var reviewLogin = ""
  var reviewScopes = ""
  private var approvedLogin: URL?
  var remember = true
  var trustRoutineReads = false
  var canRemember: Bool { !local && (needsSecret || mode == "oauth") }
  var reuseAddress: Bool { profile?.id == "custom.http" && replacement != nil && trimmedAddress.isEmpty && mode != "none" }
  var manual = false
  var clientID = ""
  var redirect: String?
  var metadataSupported = false
  var search = ""
  var toolSearch = ""
  var tools: [String] = []
  var matches: [String: [Editor]] = [:]
  var message: String?
  var stage = ""
  var working: Bool { !stage.isEmpty }
  var local: Bool {
    if profile?.local == true { return true }
    guard profile?.editable == true, let host = URL(string: trimmedAddress)?.host?.lowercased()
    else { return false }
    return ["127.0.0.1", "::1", "[::1]", "localhost"].contains(host)
  }
  var trimmedAddress: String { address.trimmingCharacters(in: .whitespacesAndNewlines) }
  var arguments: [String] {
    args.components(separatedBy: .newlines).map { $0.trimmingCharacters(in: .whitespaces) }.filter {
      !$0.isEmpty
    }
  }
  var needsSecret: Bool { mode == "key" || mode == "token" }
  var needsPair: Bool { mode == "key" && profile?.id == "chroma.scenario" }
  func clearCredentials() {
    secret = ""
    keySecret = ""
  }
  var enteredCredential: String? {
    guard needsSecret else { return nil }
    let key = secret.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !key.isEmpty else { return nil }
    if !needsPair { return key }
    let value = keySecret.trimmingCharacters(in: .whitespacesAndNewlines)
    guard !value.isEmpty, !key.contains(":") else { return nil }
    return key + ":" + value
  }
  var valid: Bool {
    guard let profile, !working, model.connected, !model.snapshot.offline,
      !label.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, label.count <= 60
    else { return false }
    if account != nil { return true }
    if profile.program { return review != nil && approved }
    if profile.editable && trimmedAddress.isEmpty && !reuseAddress { return false }
    if local && (!approved || mode != "none") { return false }
    return !needsSecret || enteredCredential != nil
  }
  var primaryTitle: String {
    if account != nil { return "Check Again" }
    if mode == "oauth" { return "Sign In with Browser" }
    if mode == "stdio" { return "Run Once & Check" }
    return "Connect"
  }
  private var attempt: String?
  private var poll: Task<Void, Never>?
  private var generation = UUID()
  private var active = true

  init(model: Model, route: SetupRoute) {
    self.model = model
    fromPicker = route.provider == nil
    if let profile = route.provider { select(profile) }
    account = route.account
  }
  func select(_ profile: Provider, replacing old: ServerAccount? = nil) {
    self.profile = profile
    account = nil
    replacement = old?.id
    remember = old?.remembered == true || old?.saveFailed == true || old == nil
    label = old?.label ?? profile.name
    mode = old.flatMap { profile.modes.contains($0.mode) ? $0.mode : nil } ?? profile.modes[0]
    clearCredentials()
    address = profile.address
    trustRoutineReads = old?.trustRoutineReads == true && old?.local == false
    path = ""
    args = ""
    approved = false
    review = nil
    manual = false
    clientID = ""
    redirect = nil
    search = ""
    tools = []
    toolSearch = ""
    message = nil
  }
  func back() {
    guard !working else { return }
    clearCredentials()
    account = nil
    replacement = nil
    profile = nil
    message = nil
  }
  func chooseProgram() {
    let panel = NSOpenPanel()
    panel.title = "Choose an installed MCP program"
    panel.message = "Select the executable file. Hub will show its identity before it runs."
    panel.canChooseDirectories = false
    panel.allowsMultipleSelection = false
    panel.prompt = "Review"
    panel.showsHiddenFiles = true
    if panel.runModal() == .OK, let url = panel.url {
      path = url.path
      resetReview()
      inspect()
    }
  }
  func resetReview() {
    review = nil
    approved = false
    message = nil
  }
  func inspect() {
    guard !path.isEmpty, !working else { return }
    stage = "inspecting"
    let original = path
    let parameters = arguments
    Task {
      defer { stage = "" }
      do {
        let value: ProgramReview = try await model.broker.call(
          "servers.inspect", ["path": original, "args": parameters])
        if path == original && arguments == parameters {
          review = value
          message = nil
        }
      } catch { message = error.localizedDescription }
    }
  }
  func load(_ item: ServerAccount) async {
    do {
      let v: ServerTools = try await model.broker.call("servers.tools", ["account": item.id])
      guard active, account?.id == item.id else { return }
      account = v.account
      tools = v.tools
      matches = v.matches ?? [:]
    } catch { message = error.localizedDescription }
  }
  func connect() {
    guard let profile, valid else { return }
    let method: String
    var params: [String: Any]
    if let item = account {
      method = "servers.recheck"
      params = ["account": item.id]
    } else {
      method = "servers.start"
      params = [
        "provider": profile.id, "mode": mode, "label": label, "local": local, "manual": manual,
      ]
      if let replacement { params["replaceAccount"] = replacement }
      if profile.editable && !reuseAddress { params["address"] = trimmedAddress }
      if canRemember { params["remember"] = remember }
      if profile.editable { params["trustRoutineReads"] = trustRoutineReads }
      if let enteredCredential { params["secret"] = enteredCredential }
      if let review {
        params["path"] = review.path
        params["args"] = review.args
        params["digest"] = review.digest
      }
    }
    clearCredentials()
    approved = false
    message = nil
    approvedLogin = nil
    stage = "checking"
    let tag = UUID()
    generation = tag
    poll = Task {
      do {
        let start: AttemptID = try await model.broker.call(method, params)
        params.removeAll()
        guard generation == tag, active else {
          let _: Ack? = try? await model.broker.call("servers.cancel", ["attempt": start.attempt])
          return
        }
        attempt = start.attempt
        while generation == tag && active {
          let v: SetupProgress = try await model.broker.call(
            "servers.progress", ["attempt": start.attempt])
          guard generation == tag, active else { return }
          if v.phase == "review" && approvedLogin != nil {
            try await Task.sleep(for: .milliseconds(200))
            continue
          }
          stage = v.phase
          if v.phase == "review" {
            guard profile.id == "custom.http", let resource = v.resource,
              let issuer = v.issuer, let login = v.login, let scopes = v.scopes else { throw HubFailure(code: "OAUTH_METADATA") }
            reviewResource = resource
            reviewLogin = login
            reviewIssuer = issuer
            reviewScopes = scopes
          }
          if let auth = v.authorize {
            guard let url = URL(string: auth), url.scheme == "https", url.user == nil,
              url.password == nil,
              url.fragment == nil, url.host != nil,
              let issuer = profile.issuer.flatMap(URL.init(string:)) ?? approvedLogin,
              issuer.scheme == "https", (url.port ?? 443) == (issuer.port ?? 443),
              url.host == issuer.host || (profile.id == "audio.elevenlabs" && url.host == "elevenlabs.io"),
              NSWorkspace.shared.open(url)
            else { throw HubFailure(code: "BROWSER_UNAVAILABLE") }
          }
          if let registration = v.registration {
            redirect = registration.redirect_uris.first
            metadataSupported = v.cimd ?? false
          }
          if let item = v.account {
            account = item
            replacement = nil
            attempt = nil
            stage = ""
            clientID = ""
            await load(item)
            await model.refresh()
            if mode == "oauth" { NSApp.activate(ignoringOtherApps: true) }
            return
          }
          try await Task.sleep(for: .milliseconds(v.phase == "checking" ? 230 : 620))
        }
      } catch {
        guard generation == tag, active else { return }
        if let attempt {
          let _: Ack? = try? await model.broker.call("servers.cancel", ["attempt": attempt])
        }
        attempt = nil
        stage = ""
        message = setupMessage(error)
        if let item = account { await load(item) }
        await model.refresh()
      }
    }
  }
  func approveSignIn() {
    guard let attempt, stage == "review", let issuer = URL(string: reviewLogin) else { return }
    approvedLogin = issuer
    let request = ["attempt": attempt, "issuer": reviewIssuer, "login": reviewLogin, "resource": reviewResource, "scopes": reviewScopes]
    stage = "checking"
    Task {
      do {
        let _: Ack = try await model.broker.call("servers.approve", request)
      } catch {
        guard self.attempt == attempt else { return }
        stop()
        message = setupMessage(error)
      }
    }
  }
  func register() {
    guard let attempt, stage == "registration", !clientID.isEmpty else { return }
    Task {
      do {
        let _: Ack = try await model.broker.call(
          "servers.register",
          ["attempt": attempt, "client": clientID.trimmingCharacters(in: .whitespacesAndNewlines)])
        clientID = ""
        message = nil
      } catch { message = error.localizedDescription }
    }
  }
  func stop() {
    generation = UUID()
    poll?.cancel()
    poll = nil
    if let id = attempt {
      Task {
        let _: Ack? = try? await model.broker.call("servers.cancel", ["attempt": id])
        await model.refresh()
      }
    }
    stage = ""
    attempt = nil
    message = nil
    clearCredentials()
    manual = false
    clientID = ""
    redirect = nil
    metadataSupported = false
  }
  func close() {
    active = false
    stop()
  }
  func disconnect() async -> Bool {
    guard let item = account, !working else { return false }
    do {
      let _: Ack = try await model.broker.call("servers.disconnect", ["account": item.id])
      await model.refresh()
      return true
    } catch {
      message = error.localizedDescription
      return false
    }
  }
  private func setupMessage(_ error: Error) -> String {
    guard let failure = error as? HubFailure else { return error.localizedDescription }
    if profile?.id == "chroma.comfyui-local"
      && ["NOT_MCP", "ENDPOINT_MISSING", "UNREACHABLE"].contains(failure.code)
    {
      return
        "Hub couldn’t find a ComfyUI MCP bridge there. Start the bridge and paste its local MCP URL. The standard ComfyUI web interface alone won’t work."
    }
    if failure.code == "NOT_MCP" && profile?.program == true {
      return
        "This program didn’t answer as an MCP server. Check its arguments and use its stdio mode."
    }
    return failure.localizedDescription
  }
}
