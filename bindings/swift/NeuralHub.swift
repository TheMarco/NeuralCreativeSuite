import Foundation
import NeuralHubC

public struct HubDelivery: Sendable {
  public let id: String
  public let output: Data
  public let file: URL?
}
public enum NeuralHub {
  public static func create(_ kinds: [String], existing: Bool = false) async throws -> HubDelivery {
    try await Task.detached(priority: .userInitiated) {
      let unavailable = NSError(
        domain: "NeuralHub", code: 1,
        userInfo: [
          NSLocalizedDescriptionKey:
            "Neural Hub is unavailable. Run this editor’s installer again to restore the shared Hub."
        ])
      guard let raw = hub_compose(kinds.joined(separator: ","), existing) else { throw unavailable }
      defer { hub_string_free(raw) }
      let bytes = Data(String(cString: raw).utf8)
      guard let result = try JSONSerialization.jsonObject(with: bytes) as? [String: Any] else {
        throw unavailable
      }
      if let kind = result["error"] as? String {
        let message: String
        switch kind {
        case "NO_PENDING_OFFER": message = "No media is waiting for this editor."
        case "ALREADY_RECEIVED": message = "This item has already been received."
        case "REQUEST_ENDED": message = "The creation request ended without a result."
        case "HUB_TRANSLOCATED":
          message = "macOS opened this editor from a temporary location. Quit it and run the latest suite installer for this editor."
        case "PEER_DENIED":
          message = "Open the copy of this editor in the same Neural Creative Suite folder as Hub."
        case "LEASE_EXPIRED": message = "This offer expired. Send it again from Hub Activity."
        case "GRANT_REQUIRED": message = "Review access for this editor in Neural Hub."
        case "INVALID_ARTIFACT":
          message = "The file did not pass verification. Nothing was imported."
        case "VERSION_MISMATCH":
          message = "Update the editor and Neural Hub to compatible versions."
        default: throw unavailable
        }
        throw NSError(domain: "NeuralHub", code: 2, userInfo: [NSLocalizedDescriptionKey: message])
      }
      guard let id = result["id"] as? String, let output = result["output"] as? [String: Any],
        let kind = output["kind"] as? String, kinds.contains(kind)
      else { throw unavailable }
      return HubDelivery(
        id: id, output: try JSONSerialization.data(withJSONObject: output),
        file: (result["path"] as? String).map { URL(fileURLWithPath: $0) })
    }.value
  }
}
extension NeuralHub {
  public static func inspectAudio(_ url: URL) async throws -> String {
    try await Task.detached {
      let file = try FileHandle(forReadingFrom: url)
      defer { try? file.close() }
      let bytes = try file.read(upToCount: (8 << 20) + 1) ?? Data()
      guard
        let raw = bytes.withUnsafeBytes({
          hub_inventory(true, $0.bindMemory(to: UInt8.self).baseAddress, $0.count)
        })
      else { return "This configuration cannot be inventoried." }
      defer { hub_string_free(raw) }
      let result =
        try JSONSerialization.jsonObject(with: Data(String(cString: raw).utf8)) as? [String: Any]
      guard let summary = result?["summary"] as? [String: Int] else {
        return "Unable to read the server list. The original file was left in place."
      }
      return summary.isEmpty
        ? "No saved connections."
        : summary.sorted { $0.key < $1.key }.map { "\($0.value) \($0.key)" }.joined(
          separator: " · ")
    }.value
  }
}

extension NeuralHub {
  public static func validateImport(_ id: String) async -> Bool {
    await Task.detached { hub_intake(id, nil) }.value
  }
  public static func recordImport(_ id: String, transaction: String) async -> Bool {
    await Task.detached { hub_intake(id, transaction) }.value
  }
}

#if os(macOS)
  import AppKit
  import SwiftUI

  /// The complete suite stores one copy of the five offline manuals with Hub.
  public enum HubManual: String, CaseIterable, Sendable {
    case chroma = "image"
    case vektor = "vector"
    case audacity = "audio"
    case ovp = "video"
    case hub

    fileprivate var title: String {
      switch self {
      case .chroma: "NeuralChroma Help"
      case .vektor: "NeuralVektor Help"
      case .audacity: "Audacity Studio Help"
      case .ovp: "OVP Studio Help"
      case .hub: "Neural Hub Help"
      }
    }

    public func localURL() async -> URL? {
      await Task.detached(priority: .userInitiated) { () -> URL? in
        guard let raw = hub_guide_directory() else { return nil }
        defer { hub_string_free(raw) }
        let base = URL(fileURLWithPath: String(cString: raw), isDirectory: true)
        let path = self == .hub ? "guides/hub/index.html" : "guides/\(self.rawValue)/manual/index.html"
        let page = base.appendingPathComponent(path)
        // The registry stores paths from realpath. Foundation can spell /private/var as /var.
        guard let resolved = realpath(page.path, nil) else { return nil }
        defer { free(resolved) }
        guard String(cString: resolved) == page.path,
          (try? page.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true
        else { return nil }
        return page
      }.value
    }

    // Source-only SDK builds may omit the full collection. Keep their original guides available.
    private var fallback: URL? {
      switch self {
      case .chroma: URL(string: "https://themarco.github.io/NeuralChroma/manual/")
      case .vektor: URL(string: "https://themarco.github.io/Neural-Vektor/manual/")
      case .audacity: URL(string: "https://themarco.github.io/Audacity-Studio/manual/")
      case .ovp:
        Bundle.main.url(forResource: "Studio-Help", withExtension: "html")
          ?? URL(string: "https://themarco.github.io/OVP-Studio/manual/")
      case .hub: Bundle.main.url(forResource: "NeuralHubHelp", withExtension: "html")
      }
    }

    @MainActor public func open() {
      Task {
        if let url = await localURL() ?? fallback, NSWorkspace.shared.open(url) { return }
        let alert = NSAlert()
        alert.messageText = "Couldn’t Open \(title)"
        alert.informativeText = "Run the installer again to restore the local guides."
        alert.runModal()
      }
    }
  }

  /// Always present in the Mac app menu, including when no project is open.
  public struct HubConnectionCommands: Commands {
    private let manual: HubManual?

    /// Editors with their own Help command can open HubManual directly.
    public init(manual: HubManual? = nil) { self.manual = manual }

    public var body: some Commands {
      CommandGroup(after: .appSettings) {
        Button("Manage Hub Connections…") {
          Task { @MainActor in
            if await !NeuralHub.openConnections() {
              let alert = NSAlert()
              alert.messageText = "Couldn’t Open Neural Hub"
              alert.informativeText = NeuralHub.reconnectMessage
              alert.runModal()
            }
          }
        }
      }
      // The system Help item claims Command-? even without an Apple help book.
      // Replace it only when this SDK provides the editor's manual command.
      if let manual {
        CommandGroup(replacing: .help) {
          Button(manual.title) { manual.open() }
            .keyboardShortcut("?", modifiers: .command)
          Button("Neural Hub Help") { HubManual.hub.open() }
        }
      } else {
        CommandGroup(after: .help) {
          Button("Neural Hub Help") { HubManual.hub.open() }
        }
      }
    }
  }

  extension NeuralHub {
    fileprivate static let reconnectMessage =
      "Run this editor’s installer again to restore Neural Hub and reconnect the editor. Your projects won’t change."

    fileprivate static func openConnections() async -> Bool {
      await Task.detached(priority: .userInitiated) { hub_open_connections() }.value
    }
  }

  /// Shared native control. Navigation cannot grant access or run an operation.
  public struct HubConnectionsButton: View {
    private let compact: Bool
    @State private var opening = false
    @State private var unavailable = false

    public init(compact: Bool = false) { self.compact = compact }

    public var body: some View {
      Button {
        opening = true
        Task {
          let opened = await NeuralHub.openConnections()
          opening = false
          unavailable = !opened
        }
      } label: {
        if compact {
          Image(systemName: "slider.horizontal.3")
        } else {
          Text("Manage Hub Connections…")
        }
      }
      .disabled(opening)
      .help("Manage Hub Connections")
      .accessibilityLabel("Manage Hub Connections")
      .alert("Couldn’t Open Neural Hub", isPresented: $unavailable) {
        Button("OK", role: .cancel) {}
      } message: {
        Text(NeuralHub.reconnectMessage)
      }
    }
  }
#endif
