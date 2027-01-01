// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
  import SwiftUI

  private struct GuideAnchor: PreferenceKey {
    static let defaultValue: [String: Anchor<CGRect>] = [:]
    static func reduce(
      value: inout [String: Anchor<CGRect>],
      nextValue: () -> [String: Anchor<CGRect>]
    ) {
      value.merge(nextValue(), uniquingKeysWith: { first, _ in first })
    }
  }

  extension View {
    /// Place on the actual button, slider or canvas. Never perform its action.
    public func guideTarget(_ id: String) -> some View {
      transformAnchorPreference(key: GuideAnchor.self, value: .bounds) { $0[id] = $1 }
    }

    /// Call on the workspace. Supply an opaque local identity and only the
    /// boolean flags registered for this manual. reveal may show a pane.
    @MainActor public func guidedHelp(
      _ session: GuideSession, document: String?, flags: [String],
      reveal: @escaping (String) -> Void = { _ in }
    ) -> some View {
      modifier(GuideHost(session: session, document: document, flags: flags, reveal: reveal))
    }
  }

  private struct GuideDestination: Equatable {
    let topic, target: String
    let index: Int

    init(_ lesson: LessonAnswer) {
      topic = lesson.source.id
      target = lesson.current.target
      index = lesson.bookmark.index
    }
  }

  @MainActor
  private struct GuideHost: ViewModifier {
    let session: GuideSession
    let document: String?
    let flags: [String]
    let reveal: (String) -> Void
    private var destination: GuideDestination? {
      session.presented ? nil : session.guide.map(GuideDestination.init)
    }

    func body(content: Content) -> some View {
      content
        .onChange(of: document, initial: true) { _, value in
          session.update(document: value, flags: flags)
        }
        .onChange(of: flags) { _, value in session.update(document: document, flags: value) }
        .onChange(of: destination, initial: true) { _, place in
          if let place { reveal(place.target) }
        }
        .onDisappear { session.finish() }
        .sheet(
          isPresented: Binding(
            get: { session.presented },
            set: { active in
              if !active && session.presented { session.finish() }
            })
        ) { GuideReader(model: session) }
        .onReceive(
          NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)
        ) { _ in
          if session.presented { Task { await session.local.refresh() } }
        }
        .overlayPreferenceValue(GuideAnchor.self) { anchors in
          if let place = destination, let lesson = session.guide {
            GeometryReader { proxy in
              let rect = anchors[place.target].map { proxy[$0] }
              GuideOverlay(model: session, lesson: lesson, size: proxy.size, rect: rect)
            }
          }
        }
    }
  }

  struct GuidePlacement {
    let target: CGRect
    let center: CGPoint
    let canMove: Bool

    init(_ rect: CGRect?, workspace: CGSize, card: CGSize, alternate: Bool = false) {
      let bounds = CGRect(origin: .zero, size: workspace)
      let anchor = rect?.intersection(bounds) ?? .null
      target = anchor
      let width = card.width
      let height = card.height
      let margin: CGFloat = 14
      var overlaps = false
      var x = workspace.width - width - margin
      var y = workspace.height - height - margin
      if !anchor.isEmpty {
        x = anchor.midX - width / 2
        y = anchor.midY - height / 2
        if workspace.width - anchor.maxX >= width + margin * 2 {
          x = anchor.maxX + margin
        } else if anchor.minX >= width + margin * 2 {
          x = anchor.minX - width - margin
        } else if workspace.height - anchor.maxY >= height + margin * 2 {
          y = anchor.maxY + margin
        } else if anchor.minY >= height + margin * 2 {
          y = anchor.minY - height - margin
        } else {
          // A waveform or canvas may span the whole workspace. Offer the
          // opposite corner without touching the selection or the lesson.
          overlaps = true
          let right = (anchor.midX < workspace.width / 2) != alternate
          let bottom = (anchor.midY < workspace.height / 2) != alternate
          x = right ? workspace.width - width - margin : margin
          y = bottom ? workspace.height - height - margin : margin
        }
      }
      canMove = overlaps && (workspace.width > width + 2 * margin
        || workspace.height > height + 2 * margin)
      center = CGPoint(
        x: min(max(margin, x), max(margin, workspace.width - margin - width)) + width / 2,
        y: min(max(margin, y), max(margin, workspace.height - margin - height)) + height / 2)
    }
  }

  @MainActor
  private struct GuideOverlay: View {
    let model: GuideSession
    let lesson: LessonAnswer
    let size: CGSize
    let rect: CGRect?
    @State private var height: CGFloat = 200
    @State private var alternate = false
    var body: some View {
      let width = min(334, max(160, size.width - 28))
      let location = GuidePlacement(
        rect, workspace: size, card: CGSize(width: width, height: height),
        alternate: alternate)
      let anchor = location.target
      if !anchor.isEmpty {
        RoundedRectangle(cornerRadius: 7)
          .strokeBorder(Color.accentColor, lineWidth: 2.5)
          .frame(width: anchor.width + 6, height: anchor.height + 6)
          .position(x: anchor.midX, y: anchor.midY)
          .allowsHitTesting(false).accessibilityHidden(true)
      }
      GuideCard(model: model, lesson: lesson, anchored: !anchor.isEmpty, canMove: location.canMove) {
        alternate.toggle()
      }
        .onChange(of: GuideDestination(lesson)) { _, _ in alternate = false }
        .frame(width: width)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 13))
        .overlay(RoundedRectangle(cornerRadius: 13).stroke(.primary.opacity(0.15)))
        .shadow(color: .black.opacity(0.24), radius: 14, y: 6)
        .onGeometryChange(for: CGFloat.self) {
          $0.size.height
        } action: { value in
          if value > 0 { height = value }
        }
        .position(location.center)
    }
  }

  @MainActor
  private struct GuideCard: View {
    let model: GuideSession
    let lesson: LessonAnswer
    let anchored, canMove: Bool
    let move: () -> Void
    private enum Extra { case why, stuck }
    @State private var more: Extra?

    var body: some View {
      let index = lesson.bookmark.index
      let step = lesson.current
      VStack(alignment: .leading, spacing: 9) {
        HStack {
          Text(verbatim: lesson.source.title).font(.caption.weight(.semibold))
            .lineLimit(1).foregroundStyle(.secondary)
          Spacer()
          Text("\(index + 1) of \(lesson.steps.count)").monospacedDigit().font(.caption)
          if canMove {
            Button("Move tip", action: move).buttonStyle(.link)
              .help("Move this tip to the opposite corner")
          }
          Button("Done") { model.finish() }.buttonStyle(.link)
        }
        ProgressView(value: Double(index + 1), total: Double(lesson.steps.count))
          .progressViewStyle(.linear).controlSize(.small)
        Text(verbatim: step.label).font(.headline)
        Text(verbatim: step.instruction).textSelection(.enabled)
        if !step.ready {
          Text("Then · \(step.detail)").font(.callout).foregroundStyle(.secondary)
        }
        if more == .stuck, let recovery = step.recovery {
          Text(verbatim: recovery).font(.callout).textSelection(.enabled)
        } else if more == .why && step.ready {
          Text(verbatim: step.detail).font(.callout).foregroundStyle(.secondary)
        }
        if !anchored {
          Text("The control is out of view. Follow the directions above or return to the answer.")
            .font(.caption).foregroundStyle(.secondary)
        }
        HStack {
          Button("Ask about this") { model.open() }.buttonStyle(.link)
          if step.ready {
            Button(more == .why ? "Less" : "Why?") {
              more = more == .why ? nil : .why
            }.buttonStyle(.link)
          }
          if step.recovery != nil {
            Button(more == .stuck ? "Hide tip" : "Stuck?") {
              more = more == .stuck ? nil : .stuck
            }.buttonStyle(.link)
          }
        }.controlSize(.small)
        HStack {
          Spacer()
          Button("Previous") { model.move(-1) }.disabled(index == 0 || model.busy)
          if index + 1 < lesson.steps.count {
            Button("Next") { model.move(1) }.buttonStyle(.borderedProminent).disabled(
              !step.ready || model.busy)
          } else {
            Button("Finish") { model.finish() }.buttonStyle(.borderedProminent)
          }
        }.controlSize(.small)
      }
      .font(.body).foregroundStyle(.primary).buttonStyle(.bordered)
      .onChange(of: GuideDestination(lesson)) { _, _ in more = nil }
      .padding(14).fixedSize(horizontal: false, vertical: true)
    }
  }
#endif
