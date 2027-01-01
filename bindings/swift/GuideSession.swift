// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
  import Foundation
  import Observation

  struct LessonLink: Decodable, Sendable, Identifiable {
    let id, title: String
  }

  struct LessonPlace: Codable, Sendable {
    let app, platform, version, revision, locale, scope, topic, state: String
    var index: Int
  }

  struct LessonStep: Decodable, Sendable {
    struct Preview: Decodable, Sendable { let label, instruction, detail: String }
    let label, instruction, detail, target: String
    let ready: Bool
    let recovery: String?
    let preview: Preview?
  }

  struct LessonAnswer: Decodable, Sendable {
    let source: LessonLink
    let summary: String
    let definition: String?
    let steps: [LessonStep]
    let bookmark: LessonPlace
    var focus: Int
    struct Advice: Decodable, Sendable { let heading, message: String }
    let advice: Advice?
    let followUp: Bool
    var selection: HubHelpClient.Selection?
    var current: LessonStep { steps[bookmark.index] }
  }

  struct ManualReading: Decodable, Sendable {
    let source: LessonLink
    let passages: [String]
    var bookmark: LessonPlace
    var focus: Int
    var selection: HubHelpClient.Selection?

    mutating func highlight(_ index: Int) {
      guard passages.indices.contains(index) else { return }
      bookmark.index += index - focus
      focus = index
    }
  }

  struct LessonReply: Decodable, Sendable {
    var answer: LessonAnswer?
    var reference: ManualReading?
    var bookmark: LessonPlace? { answer?.bookmark ?? reference?.bookmark }
    let related: [LessonLink]
  }

  struct GuideTurn: Identifiable {
    let id = UUID()
    let question: String
    var reply: LessonReply
    var local = false
  }

  /// Text, context and navigation stay inside the editor. The only model payload
  /// is an optional choice between authored excerpts returned by the manual.
  @Observable @MainActor
  public final class GuideSession {
    private struct Query: Encodable, Sendable {
      let scope: String
      let flags: [String]
      var text = ""
      var bookmark: LessonPlace?
      var topic: String?
      var index = 0
      var catalog = false
      var browse = false
    }

    public let editor: String
    private let registry, book: String
    private let compatible: Bool
    public let local = LocalHelp()
    public private(set) var presented = false
    /// A scroll container may need to bring an offscreen control into view.
    /// This is only a destination from the validated local registry.
    public var currentTarget: String? { presented ? nil : guide?.current.target }

    private(set) var lessons = [LessonLink]()
    private(set) var turns = [GuideTurn]()
    private(set) var busy = false
    private(set) var error: String?
    private(set) var guide: LessonAnswer?
    var draft = ""
    var setup = false
    var browsing = false

    @ObservationIgnored private var scope = UUID().uuidString
    @ObservationIgnored private var flags = [String]()
    @ObservationIgnored private var document: String?
    @ObservationIgnored private var generation = 0
    @ObservationIgnored private var pending: Task<Void, Never>?
    @ObservationIgnored private var liveRequest: (topic: String, index: Int)?

    /// A command-line harness can have its own unrelated Info.plist.
    /// Real app bundles must include an exact marketing version.
    static func matchesApp(registry: String, bundled: Bool, version: String?) -> Bool {
      guard
        let host = try? JSONSerialization.jsonObject(with: Data(registry.utf8))
          as? [String: Any], let expected = host["version"] as? String,
        host["platform"] as? String == "mac"
      else { return false }
      return !bundled || version == expected
    }

    public init(editor: String, registry: String, book: String) {
      self.editor = editor
      self.registry = registry
      self.book = book
      let bundle = Bundle.main
      self.compatible = Self.matchesApp(
        registry: registry,
        bundled: bundle.bundleURL.pathExtension.lowercased() == "app"
          || (bundle.object(forInfoDictionaryKey: "CFBundlePackageType") as? String) == "APPL",
        version: bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String)
    }

    public func open() {
      guard !presented else { return }
      invalidate()
      liveRequest = nil
      presented = true
      setup = false
      browsing = false
      if lessons.isEmpty {
        let q = Query(scope: scope, flags: [], catalog: true)
        Task { [weak self] in
          guard let self, let menu = await self.lookup(q), q.scope == self.scope else { return }
          self.lessons = menu.related
        }
      }
      Task { [weak self] in await self?.local.refresh() }
    }

    func clear() {
      invalidate()
      guide = nil
      liveRequest = nil
      draft = ""
      turns.removeAll()
      scope = UUID().uuidString
    }

    public func finish() {
      presented = false
      setup = false
      browsing = false
      clear()
    }

    private func invalidate() {
      generation += 1
      pending?.cancel()
      pending = nil
      busy = false
      local.cancel()
      error = nil
    }

    /// Document is compared only in this process. The manual sees a random
    /// generation. A different document can never inherit a chat or bookmark.
    public func update(document: String?, flags: [String]) {
      let next = Array(Set(flags)).sorted()
      if self.document != document {
        let wasOpen = presented
        self.document = document
        self.flags = next
        finish()
        if wasOpen { open() }
      } else if next != self.flags {
        self.flags = next
        local.cancel()
        if let place = liveRequest {
          follow(place.topic, at: place.index)
        }
      }
    }

    private func lookup(_ q: Query) async -> LessonReply? {
      guard compatible, let data = try? JSONEncoder().encode(q),
        let reply = await HubHelpClient.manual(
          registry: registry, book: book,
          query: String(decoding: data, as: UTF8.self)),
        let result = try? JSONDecoder().decode(LessonReply.self, from: reply)
      else { return nil }
      if let a = result.answer {
        guard a.steps.indices.contains(a.bookmark.index), a.steps.indices.contains(a.focus),
          a.bookmark.scope == q.scope
        else { return nil }
      }
      if let ref = result.reference {
        guard result.answer == nil, ref.passages.indices.contains(ref.focus),
          ref.bookmark.index >= ref.focus, ref.bookmark.scope == q.scope,
          ref.source.id == ref.bookmark.topic, ref.source.id.hasPrefix("manual.")
        else { return nil }
      }
      return result
    }

    func ask(_ input: String, topic: String? = nil, preserveDraft: Bool = false) {
      let text = input.trimmingCharacters(in: .whitespacesAndNewlines)
      guard presented, !busy, !text.isEmpty else { return }
      guard text.utf8.count <= 2048, !text.utf8.contains(0) else {
        error = "Try a shorter question."
        return
      }
      let bookmark =
        guide?.bookmark ?? turns.last(where: { $0.reply.bookmark != nil })?.reply.bookmark
      let query = Query(
        scope: scope, flags: flags, text: topic == nil ? text : "",
        bookmark: topic == nil ? bookmark : nil, topic: topic, browse: topic != nil)
      invalidate()
      let stamp = generation
      let optIn = local.enabled
      browsing = false
      busy = true
      pending = Task { [weak self] in
        guard let self else { return }
        var result = await self.lookup(query)
        guard stamp == self.generation else { return }
        self.pending = nil
        self.busy = false
        let selection = result?.answer?.selection ?? result?.reference?.selection
        result?.answer?.selection = nil
        result?.reference?.selection = nil
        guard let result else {
          self.error = "This guide couldn’t load. Check that this editor and its manual match."
          return
        }
        if result.bookmark != nil { self.guide = nil }
        self.liveRequest = nil
        let item = GuideTurn(question: text, reply: result)
        if self.turns.count == 8 { self.turns.removeFirst() }
        self.turns.append(item)
        if !preserveDraft && self.draft.trimmingCharacters(in: .whitespacesAndNewlines) == text {
          self.draft = ""
        }
        if let selection, self.flags == query.flags, optIn, selection.question == text,
          selection.candidates.count == (result.answer?.steps.count ?? result.reference?.passages.count)
        {
          let id = item.id
          self.local.choose(selection) { [weak self] index in
            guard let self, self.presented, stamp == self.generation,
              let last = self.turns.indices.last, self.turns[last].id == id
            else { return }
            self.turns[last].reply.answer?.focus = index
            self.turns[last].reply.reference?.highlight(index)
            self.turns[last].local = true
          }
        }
      }
    }

    func show() {
      guard let a = guide ?? turns.last?.reply.answer else { return }
      follow(a.source.id, at: a.bookmark.index)
    }

    func showStep(_ index: Int) {
      guard !busy, let answer = turns.last?.reply.answer, answer.steps.indices.contains(index) else {
        return
      }
      follow(answer.source.id, at: index)
    }

    /// Call only after a user action succeeded. A destructive operation can
    /// consume a selection, so advance before processing the new context.
    public func completed(_ target: String) {
      guard !presented, guide?.current.target == target else { return }
      move(1)
    }

    func move(_ distance: Int) {
      guard !busy, let a = guide, distance == -1 || (distance == 1 && a.current.ready)
      else { return }
      let index = a.bookmark.index + distance
      guard a.steps.indices.contains(index) else { return }
      follow(a.source.id, at: index)
    }

    private func follow(_ topic: String, at index: Int) {
      invalidate()
      let stamp = generation
      let query = Query(scope: scope, flags: flags, topic: topic, index: index)
      liveRequest = (topic, index)
      busy = true
      pending = Task { [weak self] in
        guard let self else { return }
        let answer = await self.lookup(query)?.answer
        guard self.generation == stamp else { return }
        self.busy = false
        self.pending = nil
        guard let answer else {
          self.liveRequest = nil
          self.guide = nil
          self.error = "Couldn’t find this step in the current guide."
          self.presented = true
          return
        }
        self.guide = answer
        self.presented = false
      }
    }
  }
#endif
