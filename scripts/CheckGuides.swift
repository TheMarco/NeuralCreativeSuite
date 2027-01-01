// Uses the real SwiftUI state machine and the editor's in-process Rust API.
import AppKit
import SwiftUI

@main struct CheckGuides {
  @MainActor static func wait(_ model: GuideSession) async throws {
    for _ in 0..<200 {
      if !model.busy && !model.lessons.isEmpty { break }
      try await Task.sleep(for: .milliseconds(10))
    }
    precondition(!model.busy && !model.lessons.isEmpty && model.error == nil)
  }

  @MainActor static func capture<V: View>(_ view: V, size: CGSize, file: String) async throws {
    let host = NSHostingView(rootView: view.frame(width: size.width, height: size.height))
    let window = NSWindow(
      contentRect: NSRect(origin: .init(x: -10000, y: 60), size: size),
      styleMask: [.borderless], backing: .buffered, defer: false)
    window.contentView = host
    window.appearance = NSAppearance(named: .darkAqua)
    window.orderFrontRegardless()
    try await Task.sleep(for: .milliseconds(280))
    host.layoutSubtreeIfNeeded()
    let bitmap = host.bitmapImageRepForCachingDisplay(in: host.bounds)!
    host.cacheDisplay(in: host.bounds, to: bitmap)
    let data = bitmap.representation(using: .png, properties: [:])!
    try data.write(to: URL(fileURLWithPath: file))
    window.orderOut(nil)
  }

  @MainActor static func main() async throws {
    _ = NSApplication.shared
    NSApp.setActivationPolicy(.accessory)
    let source = "scripts/help-fixture/"
    let registry = try String(contentsOfFile: source + "host.json", encoding: .utf8)
    precondition(GuideSession.matchesApp(registry: registry, bundled: true, version: "1.0"))
    precondition(!GuideSession.matchesApp(registry: registry, bundled: true, version: "1.1"))
    precondition(!GuideSession.matchesApp(registry: registry, bundled: true, version: nil))
    precondition(GuideSession.matchesApp(registry: registry, bundled: false, version: "16.0"))
    let model = GuideSession(
      editor: "Audio", registry: try String(contentsOfFile: source + "host.json", encoding: .utf8),
      book: try String(contentsOfFile: source + "book.json", encoding: .utf8))
    let shots = CommandLine.arguments.dropFirst().first
    model.update(document: "session", flags: [])
    model.open()
    model.ask("How do I add reverb?")
    try await wait(model)
    let manual = model.turns.last?.reply.reference
    precondition(manual?.source.id == "manual.routing" && manual?.focus == 0)
    precondition(manual?.selection == nil && model.currentTarget == nil)
    model.show()
    precondition(model.presented && model.guide == nil)
    model.ask("What’s next?")
    try await wait(model)
    precondition(model.turns.last?.reply.reference?.focus == 1)
    if let shots {
      try await capture(
        GuideReader(model: model), size: .init(width: 540, height: 542), file: shots + "/manual.png"
      )
    }
    model.clear()
    model.ask("Make just these words quieter", topic: "gain")
    try await wait(model)
    model.ask("What's next?")
    try await wait(model)
    precondition(model.turns.last?.reply.answer?.bookmark.index == 0)
    model.ask("What's next?")
    try await wait(model)
    precondition(model.turns.last?.reply.answer?.bookmark.index == 1)
    model.clear()
    model.ask("How do I make these words quieter?")
    try await wait(model)
    precondition(model.turns.last?.reply.answer?.source.id == "gain")
    precondition(!model.local.enabled && model.turns.last?.local == false)
    if let shots {
      try await capture(
        GuideReader(model: model), size: .init(width: 540, height: 542), file: shots + "/reader.png"
      )
    }
    model.show()
    try await wait(model)
    precondition(!model.presented && model.currentTarget == "wave")
    model.completed("unrelated")
    precondition(model.guide?.bookmark.index == 0)
    model.completed("wave")
    try await wait(model)
    precondition(model.guide?.current.target == "wave" && model.guide?.current.ready == false)
    model.update(document: "session", flags: ["range"])
    try await wait(model)
    precondition(model.guide?.current.target == "volume" && model.guide?.current.ready == true)
    model.update(document: "session", flags: [])
    try await wait(model)
    precondition(model.guide?.current.target == "wave")
    model.open()
    model.ask("zzxyzzy")
    try await wait(model)
    precondition(model.turns.last?.reply.answer == nil && model.guide?.bookmark.index == 1)
    model.show()
    try await wait(model)
    precondition(!model.presented && model.guide?.bookmark.index == 1)
    model.open()
    model.draft = "Private draft"
    model.ask("Why this step?", preserveDraft: true)
    try await wait(model)
    precondition(model.turns.last?.reply.answer?.followUp == true && model.draft == "Private draft")
    model.ask("zzxyzzy")
    try await wait(model)
    model.ask("Where is it?")
    try await wait(model)
    precondition(model.turns.last?.reply.answer?.followUp == true)
    model.ask("That didn’t work")
    try await wait(model)
    precondition(model.turns.last?.reply.answer?.advice?.message.contains("below the time ruler") == true)
    model.ask("Where is Export?")
    try await wait(model)
    precondition(model.turns.last?.reply.answer?.source.id == "export")
    model.show()
    model.update(document: "other", flags: [])
    try await Task.sleep(for: .milliseconds(75))
    precondition(model.guide == nil && model.turns.isEmpty && model.draft.isEmpty)
    model.open()
    model.ask("too loud")
    try await wait(model)
    model.show()
    try await wait(model)
    model.update(document: "other", flags: ["range"])
    try await wait(model)
    model.move(1)
    try await wait(model)
    let screen = CGSize(width: 720, height: 410)
    let anchor = CGRect(x: 530, y: 154, width: 150, height: 28)
    let card = CGSize(width: 334, height: 210)
    let place = GuidePlacement(anchor, workspace: screen, card: card)
    let box = CGRect(
      x: place.center.x - card.width / 2, y: place.center.y - card.height / 2,
      width: card.width, height: card.height)
    precondition(!place.canMove)
    let full = CGRect(origin: .zero, size: screen)
    let corner = GuidePlacement(full, workspace: screen, card: card)
    let opposite = GuidePlacement(full, workspace: screen, card: card, alternate: true)
    precondition(corner.canMove && opposite.canMove)
    precondition(abs(corner.center.x - opposite.center.x) >= card.width)
    for placement in [corner, opposite] {
      let bounds = CGRect(x: placement.center.x - card.width / 2,
                          y: placement.center.y - card.height / 2,
                          width: card.width, height: card.height)
      precondition(full.contains(bounds))
    }
    precondition(!box.intersects(anchor) && CGRect(origin: .zero, size: screen).contains(box))
    if let shots {
      let workspace = ZStack {
        Color(nsColor: .windowBackgroundColor)
        VStack(alignment: .leading) {
          Text("Gain")
          Slider(value: .constant(0.55)).guideTarget("volume")
        }.frame(width: 148).position(x: 603, y: 167)
      }.guideTarget("wave").guidedHelp(model, document: "other", flags: ["range"])
      try await capture(workspace, size: screen, file: shots + "/guided.png")
    }
    model.finish()
    precondition(model.turns.isEmpty && model.guide == nil && !model.presented && model.currentTarget == nil)
    print(
      "PASS SwiftUI offline question, guide, missing/restored selection, follow-up, document change and layout"
    )
  }
}
