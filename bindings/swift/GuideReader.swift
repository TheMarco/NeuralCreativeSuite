// SPDX-License-Identifier: GPL-3.0-or-later
#if os(macOS)
  import SwiftUI

  @MainActor
  struct GuideReader: View {
    @Bindable var model: GuideSession
    @State private var filter = ""
    @FocusState private var writing: Bool
    private var last: GuideTurn? { model.turns.last }

    var body: some View {
      VStack(spacing: 0) {
        HStack(spacing: 15) {
          Label("Ask \(model.editor)", systemImage: "questionmark.circle")
            .font(.title3.weight(.semibold))
          Spacer()
          if !model.setup {
            Button(model.browsing ? "Back" : "Guides") {
              model.browsing.toggle()
              filter = ""
            }.disabled(model.busy)
          }
          if !model.browsing && !model.setup {
            Button(model.local.title) {
              model.local.cancel()
              model.setup = true
            }.disabled(model.busy)
          }
          Button {
            model.finish()
          } label: {
            Image(systemName: "xmark.circle.fill")
          }
          .accessibilityLabel("Close help").keyboardShortcut(.cancelAction)
        }
        .buttonStyle(.plain).padding(.horizontal, 22).frame(height: 54)
        Divider()
        if model.setup {
          ScrollView { LocalHelpControls(model.local, editor: model.editor).padding(24) }
        } else if model.browsing {
          TextField("Find a guide", text: $filter).textFieldStyle(.roundedBorder)
            .padding(.horizontal, 22).padding(.top, 14)
          ScrollView {
            let matches = model.lessons.filter {
              filter.isEmpty || $0.title.localizedCaseInsensitiveContains(filter)
            }
            if matches.isEmpty {
              Text("Try a shorter word or ask in your own words in chat.").padding(20)
            } else {
              links(matches).padding(22)
            }
          }
        } else {
          conversation
        }
        if let issue = model.error { Text(issue).foregroundStyle(.orange).padding(10) }
        if model.busy || model.local.choosing {
          HStack {
            ProgressView().controlSize(.small)
            Text(model.busy ? "Looking in the manual…" : "Finding a relevant step on this Mac…")
            Spacer()
            if model.local.choosing { Button("Stop") { model.local.cancel() } }
          }.padding(.horizontal, 22).padding(.vertical, 8)
        }
        Divider()
        if model.setup || model.browsing {
          HStack {
            Button("Back to chat") {
              model.setup = false
              model.browsing = false
            }
            Spacer()
          }.padding(18)
        } else {
          composer
        }
      }
      .frame(width: 540, height: 542)
      .background(Color(nsColor: .windowBackgroundColor))
      .onAppear { writing = true }
      .onChange(of: model.setup || model.browsing) { _, active in writing = !active }
    }

    private var conversation: some View {
      ScrollViewReader { proxy in
        ScrollView {
          VStack(alignment: .leading, spacing: 18) {
            if model.turns.isEmpty {
              VStack(alignment: .leading, spacing: 10) {
                Label("Offline guide", systemImage: "book").font(.callout.weight(.semibold))
                  .foregroundStyle(.secondary)
                Text("What would you like to do?").font(.title.weight(.semibold))
                Text(
                  "Ask a question to search the manual, or choose a walkthrough. Show me points to each control."
                )
                .foregroundStyle(.secondary)
              }
              links(Array(model.lessons.prefix(4)))
              if model.local.invite {
                Button("Explore optional on-device highlights with LFM3…") { model.setup = true }
                  .buttonStyle(.link)
              }
            }
            ForEach(model.turns) { turn in
              let active = turn.id == last?.id
              VStack(alignment: .leading, spacing: 10) {
                Text(verbatim: turn.question).padding(.vertical, 8).padding(.horizontal, 12)
                  .background(
                    Color.accentColor.opacity(0.12), in: RoundedRectangle(cornerRadius: 12)
                  )
                  .frame(maxWidth: .infinity, alignment: .trailing)
                if let a = turn.reply.answer {
                  reply(a, local: turn.local, active: active)
                  if active && !turn.reply.related.isEmpty {
                    DisclosureGroup("Related guides") {
                      links(turn.reply.related).padding(.top, 6)
                    }
                  }
                } else if let ref = turn.reply.reference {
                  Label(turn.local ? "Editor manual · LFM3 highlight" : "Editor manual", systemImage: "book")
                    .font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                  Text(verbatim: ref.source.title).font(.title2.bold())
                  ForEach(ref.passages.indices, id: \.self) { index in
                    Text(verbatim: ref.passages[index])
                      .textSelection(.enabled)
                      .frame(maxWidth: .infinity, alignment: .leading)
                      .padding(10)
                      .background(
                        Color.accentColor.opacity(index == ref.focus ? 0.1 : 0),
                        in: RoundedRectangle(cornerRadius: 8))
                  }
                  if active && !turn.reply.related.isEmpty {
                    DisclosureGroup("Related manual sections") {
                      links(turn.reply.related).padding(.top, 6)
                    }
                  }
                } else {
                  Text("I couldn’t find that in \(model.editor)’s manual. Try the tool name or describe what you want to change.")
                    .font(.headline)
                  if active {
                    if model.guide != nil {
                      Button {
                        model.show()
                      } label: {
                        Label("Resume guide", systemImage: "scope")
                      }
                      .buttonStyle(.borderedProminent).disabled(model.busy)
                    }
                    Button("Browse walkthroughs") { model.browsing = true }
                      .buttonStyle(.link).disabled(model.busy)
                  }
                }
              }.id(turn.id)
            }
          }
          .frame(maxWidth: .infinity, alignment: .leading)
          .padding(22)
        }
        .onAppear { if let id = last?.id { proxy.scrollTo(id, anchor: .top) } }
        .onChange(of: last?.id) { _, id in
          if let id { proxy.scrollTo(id, anchor: .top) }
          writing = true
        }
      }
    }

    private func links(_ items: [LessonLink]) -> some View {
      VStack(spacing: 6) {
        ForEach(items) { link in
          Button {
            model.ask(link.title, topic: link.id, preserveDraft: true)
          } label: {
            HStack {
              Text(verbatim: link.title).multilineTextAlignment(.leading)
              Spacer()
              Image(systemName: "chevron.right").foregroundStyle(.secondary).font(.callout)
            }
            .padding(12)
            .background(Color.primary.opacity(0.055), in: RoundedRectangle(cornerRadius: 8))
            .contentShape(Rectangle())
          }.buttonStyle(.plain).disabled(model.busy)
        }
      }
    }

    private func reply(_ answer: LessonAnswer, local: Bool, active: Bool) -> some View {
      VStack(alignment: .leading, spacing: 10) {
        Label(local ? "Editor guide · LFM3 highlight" : "Editor guide", systemImage: "book")
          .font(.caption.weight(.semibold)).foregroundStyle(.secondary)
        Text(verbatim: answer.source.title).font(.title2.bold())
        if let definition = answer.definition {
          Text(verbatim: definition).fontWeight(.medium).textSelection(.enabled)
        }
        if let advice = answer.advice {
          Text("Step \(answer.bookmark.index + 1) · \(answer.current.label)").font(.headline)
          Text(verbatim: advice.heading).fontWeight(.medium)
          Text(verbatim: advice.message).textSelection(.enabled)
        } else {
          Text(verbatim: answer.summary).textSelection(.enabled)
        }
        if active {
          let place = model.guide ?? answer
          if model.guide != nil || (!place.current.ready && answer.advice == nil) {
            VStack(alignment: .leading, spacing: 5) {
              Text("Step \(place.bookmark.index + 1) · \(place.current.label)").font(.headline)
              Text(verbatim: place.current.instruction)
            }
            .padding(12).frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.accentColor.opacity(0.1), in: RoundedRectangle(cornerRadius: 8))
          }
          Button {
            model.show()
          } label: {
            Label(model.guide == nil ? "Show me" : "Resume guide", systemImage: "scope")
          }.buttonStyle(.borderedProminent).disabled(model.busy)
          LazyVGrid(columns: Array(repeating: GridItem(.flexible(), alignment: .leading), count: 2), spacing: 8) {
            ForEach(["Where is it?", "Why this step?", "That didn’t work", "What’s next?"], id: \.self) { prompt in
              Button(prompt) { model.ask(prompt, preserveDraft: true) }
            }
          }.buttonStyle(.link).disabled(model.busy)
        }
        if answer.advice != nil {
          DisclosureGroup("Full guide") {
            Text(verbatim: answer.summary).padding(.vertical, 6)
            numbered(answer, active: active)
          }
        } else {
          numbered(answer, active: active)
        }
      }
      .fixedSize(horizontal: false, vertical: true)
    }

    private func numbered(_ answer: LessonAnswer, active: Bool) -> some View {
      VStack(alignment: .leading, spacing: 8) {
        ForEach(answer.steps.indices, id: \.self) { i in
          let step = answer.steps[i]
          let selected = answer.focus == i
          HStack(alignment: .top, spacing: 10) {
            Text("\(i + 1)").font(.callout.monospacedDigit().bold())
              .frame(width: 22, height: 22).background(Color.primary.opacity(0.1), in: Circle())
            VStack(alignment: .leading, spacing: 4) {
              Text(verbatim: step.preview?.label ?? step.label).fontWeight(.semibold)
              Text(verbatim: step.preview?.instruction ?? step.instruction).textSelection(.enabled)
              Text(verbatim: step.preview?.detail ?? step.detail).foregroundStyle(.secondary)
                .textSelection(.enabled)
            }
            if active {
              Button("Show") { model.showStep(i) }
                .accessibilityLabel("Show step \(i + 1)").buttonStyle(.link).disabled(model.busy)
            }
          }
          .padding(10).frame(maxWidth: .infinity, alignment: .leading)
          .background(
            selected ? Color.accentColor.opacity(0.11) : Color.clear,
            in: RoundedRectangle(cornerRadius: 8))
        }
      }
    }

    private var composer: some View {
      VStack(spacing: 9) {
        HStack {
          TextField(last == nil ? "How do I…" : "Ask a follow-up…", text: $model.draft)
            .accessibilityLabel("Ask a question")
            .textFieldStyle(.roundedBorder).focused($writing)
            .onSubmit { model.ask(model.draft) }
          Button("Ask") { model.ask(model.draft) }
            .buttonStyle(.borderedProminent)
            .disabled(model.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }.controlSize(.large).disabled(model.busy)
        HStack {
          Text("On this Mac · Closing help clears the conversation.")
          Spacer()
          if last != nil {
            Button("Clear chat") {
              model.clear()
              writing = true
            }.buttonStyle(.link)
          }
        }.font(.caption).foregroundStyle(.secondary)
      }
      .padding(.horizontal, 20).padding(.vertical, 14)
    }
  }
#endif
