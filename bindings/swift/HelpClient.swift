import Foundation
import NeuralHubC

/// The manual always works in-process. Model calls are limited to the user's
/// own editor, use a dedicated connection and never take a project or path.
public enum HubHelpClient {
  public struct Status: Decodable, Sendable, Equatable {
    public let installed: Bool
    public let ready: Bool
    public let enabled: Bool
    public let available: Bool
    public let revision: String
  }

  public struct Selection: Codable, Sendable {
    public let question: String
    public let candidates: [String]
    public init(question: String, candidates: [String]) {
      self.question = question
      self.candidates = candidates
    }
  }

  private struct Response: Decodable, Sendable {
    var ticket: String?
    var state: String?
    var choice: Int?
    var opened: Bool?
  }

  private struct Request: Encodable, Sendable {
    let action: String
    var enabled: Bool?
    var ticket: String?
    var selection: Selection?
  }

  private static func call<T: Decodable & Sendable>(_ request: Request, as type: T.Type) async -> T?
  {
    await Task.detached(priority: .userInitiated) {
      guard let data = try? JSONEncoder().encode(request),
        let raw = hub_help(String(decoding: data, as: UTF8.self))
      else { return nil }
      defer { hub_string_free(raw) }
      return try? JSONDecoder().decode(type, from: Data(String(cString: raw).utf8))
    }.value
  }

  public static func status() async -> Status? {
    await call(Request(action: "status"), as: Status.self)
  }

  /// Call only in response to this editor's visible opt-in or opt-out control.
  public static func setEnabled(_ enabled: Bool) async -> Status? {
    await call(Request(action: "access", enabled: enabled), as: Status.self)
  }

  public static func openSettings() async -> Bool {
    await call(Request(action: "manage"), as: Response.self)?.opened == true
  }

  // A Swift Task can be cancelled before its poll loop sends the wire
  // cancellation. Hold this editor's ticket until that cleanup has run.
  private actor Gate {
    private var occupied = false

    func choose(_ input: Selection) async -> Int? {
      let deadline = ContinuousClock.now.advanced(by: .seconds(4))
      while occupied {
        guard !Task.isCancelled, ContinuousClock.now < deadline else { return nil }
        do { try await Task.sleep(for: .milliseconds(20)) } catch { return nil }
      }
      guard !Task.isCancelled else { return nil }
      occupied = true
      defer { occupied = false }
      return await HubHelpClient.select(input)
    }
  }
  private static let gate = Gate()

  public static func choose(_ selection: Selection) async -> Int? {
    await gate.choose(selection)
  }

  private static func select(_ selection: Selection) async -> Int? {
    guard !Task.isCancelled,
      let ticket = await call(Request(action: "begin", selection: selection), as: Response.self)?
        .ticket
    else { return nil }
    let deadline = ContinuousClock.now.advanced(by: .seconds(98))
    while !Task.isCancelled && ContinuousClock.now < deadline {
      guard let reply = await call(Request(action: "poll", ticket: ticket), as: Response.self)
      else { break }
      if reply.state == "ready", let choice = reply.choice,
        selection.candidates.indices.contains(choice), !Task.isCancelled
      {
        return choice
      }
      if reply.state != "pending" { break }
      try? await Task.sleep(for: .milliseconds(125))
    }
    _ = await call(Request(action: "cancel", ticket: ticket), as: Response.self)
    return nil
  }

  public static func manual(registry: String, book: String, query: String) async -> Data? {
    await Task.detached(priority: .userInitiated) {
      guard !registry.utf8.contains(0), !book.utf8.contains(0), !query.utf8.contains(0),
        let raw = hub_help_manual(registry, book, query)
      else { return nil }
      defer { hub_string_free(raw) }
      return Data(String(cString: raw).utf8)
    }.value
  }
}
