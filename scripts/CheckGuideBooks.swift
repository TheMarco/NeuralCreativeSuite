// Test the same Mac and portable manuals as the editors. Run these lookups
// before enrollment, broker startup, consent or access to model weights.
import Foundation
import NeuralHub

extension CheckHelp {
  private struct Fixture: Decodable {
    let registry, book: String
    let questions: [String: [String]]
  }

  private struct Book: Decodable {
    struct Topic: Decodable {
      struct Step: Decodable {
        let label, instruction, detail: String
        let highlights: [String]?
        var passage: String { "\(label). \(instruction) \(detail)" }
      }
      let id: String
      let steps: [Step]
    }
    let app, platform: String
    let topics: [Topic]
  }

  private struct Reply: Decodable {
    struct Link: Decodable { let id: String }
    struct Answer: Decodable {
      struct Bookmark: Decodable { let index: Int }
      let source: Link
      let bookmark: Bookmark
      let directFocus: Bool
      let focus: Int
      let selection: HubHelpClient.Selection?
    }
    struct Reading: Decodable {
      let source: Link
      let passages: [String]
      let focus: Int
      let selection: HubHelpClient.Selection?
    }
    let answer: Answer?
    let reference: Reading?
    let related: [Link]
  }

  static func collect(role: String, file: URL, output: URL) async throws {
    let decoder = JSONDecoder()
    let fixtures = try decoder.decode([Fixture].self, from: Data(contentsOf: file))
    var platforms = Set<String>()
    var selections = [HubHelpClient.Selection]()
    var count = 0
    for fixture in fixtures {
      let book = try decoder.decode(Book.self, from: Data(fixture.book.utf8))
      try check(book.app == role && platforms.insert(book.platform).inserted, "Wrong editor or platform")
      for id in fixture.questions.keys.sorted() {
        for prompt in fixture.questions[id]! {
          let data = try JSONEncoder().encode(["scope": "sample", "text": prompt])
          guard let raw = await HubHelpClient.manual(registry: fixture.registry, book: fixture.book,
            query: String(decoding: data, as: UTF8.self)) else {
            throw Failure(description: "Missing manual reply in \(role)")
          }
          let reply = try decoder.decode(Reply.self, from: raw)
          count += 1
          if id == "-" {
            try check(reply.answer == nil && reply.reference == nil && !reply.related.isEmpty, "Expected the guide list")
            continue
          }
          if id.hasPrefix("manual.") {
            guard let reading = reply.reference, reading.source.id == id, reply.answer == nil,
              reading.passages.indices.contains(reading.focus) else {
              throw Failure(description: "Lost the manual passage in \(role) / \(id)")
            }
            if reading.passages.count > 1 {
              guard let choice = reading.selection, choice.question == prompt,
                choice.candidates == reading.passages else {
                throw Failure(description: "Invalid manual candidates in \(role) / \(id)")
              }
              selections.append(choice)
            } else {
              try check(reading.selection == nil, "Sent a single manual passage for inference")
            }
            continue
          }
          guard let answer = reply.answer, answer.source.id == id, answer.bookmark.index == 0,
            let topic = book.topics.first(where: { $0.id == id }) else {
            throw Failure(description: "Lost the first step in \(role) / \(id)")
          }
          if answer.directFocus {
            try check(answer.selection == nil && topic.steps.indices.contains(answer.focus) &&
              topic.steps[answer.focus].highlights?.isEmpty == false,
              "Invalid direct highlight in \(role) / \(id)")
            continue
          }
          if topic.steps.count == 1 {
            try check(answer.selection == nil, "Sent a single passage for inference")
            continue
          }
          guard let selection = answer.selection, selection.question == prompt,
            selection.candidates == topic.steps.map(\.passage) else {
            throw Failure(description: "Wrong passages in \(role) / \(id)")
          }
          // Two platforms may present exactly the same question and steps.
          if !selections.contains(where: {
            $0.question == selection.question && $0.candidates == selection.candidates
          }) { selections.append(selection) }
        }
      }
    }
    try check(platforms == ["mac", "portable"] && !selections.isEmpty, "Missing platform or passages")
    try JSONEncoder().encode(selections).write(to: output, options: .withoutOverwriting)
    print("\(role) · \(count) offline questions · \(selections.count) distinct passage requests")
  }

  static func exercise(role: String, file: URL) async throws {
    let questions = try JSONDecoder().decode([HubHelpClient.Selection].self,
      from: Data(contentsOf: file))
    try check(!questions.isEmpty, "Empty question list for \(role)")
    let before = ContinuousClock.now
    for (n, selection) in questions.enumerated() {
      guard let pick = await HubHelpClient.choose(selection),
        selection.candidates.indices.contains(pick) else {
        throw Failure(description: "Missing \(role) highlight for question \(n + 1)")
      }
      if (n + 1).isMultiple(of: 20) {
        print("\(role) · \(n + 1)/\(questions.count) calls")
      }
    }
    print("\(role) · \(questions.count) valid model selections in \(before.duration(to: .now))")
  }
}
