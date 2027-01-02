import SwiftUI

// All provider hosts, registration methods and header choices come from the
// verified broker. A server gets to contribute only its validated tool names.
struct Provider: Identifiable, Decodable, Hashable {
  let id, name, address, category, guide: String
  let keys, issuer: String?
  let modes: [String]
  var custom: Bool { id.hasPrefix("custom.") }
  var program: Bool { modes == ["stdio"] }
  var local: Bool { program || id == "chroma.comfyui-local" }
  var editable: Bool { !program && (custom || local) }
  var google: Bool { id == "google.design" }
  var symbol: String {
    switch id {
    case "google.design": "paintpalette"
    case "chroma.fal": "bolt.fill"
    case "chroma.scenario": "square.3.layers.3d"
    case "chroma.magnific": "arrow.up.left.and.arrow.down.right"
    case "chroma.replicate": "square.on.square.dashed"
    case "chroma.hedra": "person.wave.2"
    case "chroma.higgsfield": "video"
    case "chroma.huggingface": "cube.transparent"
    case "chroma.bfl": "mountain.2"
    case "chroma.comfyui-local": "point.3.connected.trianglepath.dotted"
    case "recraft.remote": "point.topleft.down.to.point.bottomright.curvepath"
    case "audio.elevenlabs": "waveform"
    case "dreamina.remote": "film.stack"
    case "audio.suno": "music.note"
    case "audio.tts-local": "text.bubble"
    case "custom.stdio": "terminal"
    default: "link"
    }
  }
  var authentication: String {
    if program { return "Local program" }
    if local { return "Local URL" }
    if google { return "No account" }
    if custom { return "Server URL" }
    if modes.first == "none" { return "Public or sign in" }
    if modes.contains("key") && modes.contains("oauth") { return "Sign in or key" }
    return modes.contains("key") ? "API key" : "Sign in"
  }
  func modeName(_ mode: String) -> String {
    switch mode {
    case "key":
      if id == "chroma.scenario" { return "Key and secret" }
      return id == "chroma.huggingface" ? "Access token" : "API key"
    case "token": return "MCP token"
    case "oauth": return "Browser sign-in"
    case "stdio": return "Local program"
    default: return google ? "No account required" : "No sign-in"
    }
  }
  func matches(_ search: String) -> Bool {
    let text = search.trimmingCharacters(in: .whitespacesAndNewlines)
    return text.isEmpty
      || [name, id, category, authentication, address].joined(separator: " ")
        .localizedCaseInsensitiveContains(text)
  }
}

struct ServerAccount: Identifiable, Decodable {
  let id, provider, label, mode, revision: String
  let host, error: String?
  let verified: Int64
  let expires: Int64?
  let editorTools: [String: Int]?
  let count: Int
  let expired, local, legacy: Bool
  let remembered, saveFailed, checking, renewable: Bool?
  var trustRoutineReads: Bool? = nil
  var time: String {
    guard verified > 0 else { return "Awaiting check" }
    return Date(timeIntervalSince1970: Double(verified) / 1000).formatted(
      date: .abbreviated, time: .shortened)
  }
  var toolCount: String { count == 1 ? "1 tool" : "\(count) tools" }
  var canRecheck: Bool { checking != true && !local && !expired }
  var canReconnect: Bool { checking != true && (!canRecheck || error != nil || saveFailed == true) }
  var status: String {
    if checking == true { return "Reconnecting…" }
    if expired || error == "AUTH_REQUIRED" || error == "REAUTH_REQUIRED" { return "Sign in again" }
    if error != nil { return "Check failed" }
    if verified == 0 { return "Saved" }
    return saveFailed == true ? "Session only" : toolCount
  }
}
struct SetupRoute: Identifiable {
  let id = UUID()
  var provider: Provider?
  var account: ServerAccount?
}
extension Model {
  var providers: [Provider] { snapshot.profiles ?? [] }
  var accounts: [ServerAccount] { (snapshot.servers ?? []).sorted { $0.verified > $1.verified } }
  var canAdd: Bool {
    connected && !providers.isEmpty && !modalPresented
  }
  func provider(_ id: String) -> Provider? { providers.first { $0.id == id } }
  func addServer(_ id: String? = nil, account: ServerAccount? = nil) {
    guard canAdd else { return }
    let profile = (id ?? account?.provider).flatMap { provider($0) }
    if id != nil && profile == nil {
      error = "Reopen this copy of Neural Hub to reload its provider list."
      return
    }
    serverSheet = SetupRoute(provider: profile, account: account)
  }
  func openServer(_ p: Provider) {
    addServer(p.id, account: accounts.first(where: { $0.provider == p.id }))
  }
}

struct ProviderGlyph: View {
  let profile: Provider
  var size: CGFloat = 30
  var body: some View {
    Image(systemName: profile.symbol).font(.system(size: size * 0.48, weight: .medium))
      .foregroundStyle(StudioTheme.accent)
      .frame(width: size, height: size).background(
        StudioTheme.raised, in: RoundedRectangle(cornerRadius: 6)
      )
      .overlay(RoundedRectangle(cornerRadius: 6).stroke(StudioTheme.line).allowsHitTesting(false))
      .accessibilityHidden(true)
  }
}

struct HubSearch: View {
  let title: String
  @Binding var text: String
  var body: some View {
    HStack(spacing: 7) {
      Image(systemName: "magnifyingglass").foregroundStyle(StudioTheme.muted)
      TextField(title, text: $text).textFieldStyle(.plain).accessibilityLabel(title)
      if !text.isEmpty {
        Button {
          text = ""
        } label: {
          Image(systemName: "xmark.circle.fill").foregroundStyle(StudioTheme.muted)
        }
        .buttonStyle(.plain).accessibilityLabel("Clear search")
      }
    }
    .padding(.horizontal, 9).frame(minWidth: 140, minHeight: 29)
    .background(StudioTheme.well, in: RoundedRectangle(cornerRadius: 5))
    .overlay(RoundedRectangle(cornerRadius: 5).stroke(StudioTheme.line).allowsHitTesting(false))
  }
}
