import SwiftUI

/// This surface manages the single installation. Only an editor can opt itself in.
struct HelpModelInfo: Decodable {
  struct Manifest: Decodable {
    let name, license, licensor, licenseSha256, sha256, summary: String
    let bytes: Int
  }
  struct Progress: Decodable {
    let stage: String
    let bytes: Int
  }
  struct Status: Decodable {
    let installed, incomplete: Bool
    let unavailable: String?
    let work: Progress?
  }
  let model: Manifest
  let status: Status
  let licenseText: String
  let enabledApps: [Editor]
  let offline, studioCopy: Bool
  let operation, issue: String?
  var size: String {
    ByteCountFormatter.string(fromByteCount: Int64(model.bytes), countStyle: .file)
  }
  var affected: String {
    enabledApps.isEmpty
      ? "No editors currently have local AI turned on."
      : "This turns off local AI in " + enabledApps.map(\.name).formatted(.list(type: .and)) + "."
  }
}

private enum HelpTerms: String, Identifiable {
  case download, studio, read
  var id: String { rawValue }
}

struct HelpModelView: View {
  @Bindable var model: Model
  @State private var info: HelpModelInfo?
  @State private var terms: HelpTerms?
  @State private var confirm: HelpModelInfo?
  @State private var problem: String?
  @State private var submitting = false
  @State private var generation = 0

  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 18) {
        StudioHeading(
          "Local AI for help",
          "Each editor answers from its own manual. Turn on LFM3 to help it point out the passage most relevant to your question."
        )
        if let problem {
          Label(problem, systemImage: "exclamationmark.triangle").foregroundStyle(
            StudioTheme.pending)
        }
        if let info {
          installation(info)
          editors(info)
          Text(
            "When enabled, your question and a few manual passages go to Hub on this Mac. Leave private details out of your question. Hub doesn’t send it online or save it in Activity. Reading the manual and following a guide always work without the model."
          )
          .foregroundStyle(StudioTheme.secondary).fixedSize(horizontal: false, vertical: true)
        } else if problem == nil {
          ProgressView("Checking this Mac…")
        } else {
          Button("Try again") { Task { await refresh() } }
        }
      }
      .frame(maxWidth: 800, alignment: .leading).padding(22)
      .frame(maxWidth: .infinity, alignment: .leading)
    }
    .task {
      while !Task.isCancelled {
        if !submitting { await refresh() }
        try? await Task.sleep(for: .milliseconds(info?.operation == nil ? 2400 : 500))
      }
    }
    .onChange(of: terms != nil || confirm != nil) { _, active in model.reviewingHelp = active }
    .onDisappear { model.reviewingHelp = false }
    .sheet(item: $terms) { source in
      if let info {
        ModelTermsView(info: info, source: source) { digest in
          terms = nil
          change("help.install", ["licenseSha256": digest, "source": source.rawValue])
        }
      }
    }
    .alert(
      "Remove the shared model?",
      isPresented: Binding(
        get: { confirm != nil }, set: { if !$0 { confirm = nil } }), presenting: confirm
    ) { current in
      Button("Cancel", role: .cancel) {}
      Button("Remove for all editors", role: .destructive) {
        change(
          "help.remove",
          ["sha256": current.model.sha256, "apps": current.enabledApps.map(\.rawValue)])
      }
    } message: { current in
      Text(current.affected + " The manuals, projects and any older Studio copy stay on this Mac.")
    }
  }

  private func installation(_ info: HelpModelInfo) -> some View {
    StudioSection("SHARED MODEL") {
      VStack(alignment: .leading, spacing: 12) {
        HStack(spacing: 10) {
          Image(systemName: "cpu").font(.system(size: 23)).foregroundStyle(StudioTheme.accent)
          VStack(alignment: .leading, spacing: 3) {
            Text(info.model.name).font(.headline)
            Text("\(info.size) on disk · \(info.model.license)").foregroundStyle(
              StudioTheme.secondary)
          }
          Spacer()
          if info.status.installed && info.operation == nil && info.status.unavailable == nil
            && info.issue == nil
          {
            Label("Installed", systemImage: "checkmark.circle.fill").foregroundStyle(
              StudioTheme.active)
          }
        }
        if let issue = info.issue { Text(issue).foregroundStyle(StudioTheme.pending) }
        if let unavailable = info.status.unavailable {
          Text(unavailable).foregroundStyle(StudioTheme.pending)
        }
        if let operation = info.operation {
          progress(info, operation)
        } else if info.status.installed || info.status.incomplete {
          if info.status.incomplete {
            Text("An installation didn’t finish. Remove the incomplete copy before trying again.")
          } else {
            Text(
              "Open Ask in an editor and choose Use local AI. You can change your mind in that editor or turn it off below."
            )
          }
          HStack {
            Button("Read license") { terms = .read }
            Spacer()
            Button(
              info.status.installed ? "Remove model…" : "Remove incomplete copy…",
              role: .destructive
            ) { confirm = info }
          }
        } else if info.status.unavailable == nil {
          Text(
            "One optional installation serves all four editors. After setup it works offline. Each question can take a few seconds and use extra memory, processing power and battery."
          )
          if info.studioCopy {
            Text(
              "An earlier Studio download is available. Hub can copy and verify it without using the network. The original stays in Studio, so allow another \(info.size)."
            )
          }
          if info.offline {
            Text(
              "Offline Mode is on. To download, turn it off in Settings. You can turn it back on when installation finishes."
            ).foregroundStyle(StudioTheme.secondary)
          }
          ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) { setupButtons(info) }
            VStack(alignment: .leading, spacing: 8) { setupButtons(info) }
          }
        }
      }.padding(15).disabled(submitting)
    }
  }

  @ViewBuilder private func setupButtons(_ info: HelpModelInfo) -> some View {
    if info.studioCopy {
      Button("Review & copy from Studio…") { terms = .studio }.buttonStyle(
        StudioAction(primary: true))
    }
    if info.offline {
      Button("Open network settings") { model.go(.settings) }.buttonStyle(
        StudioAction(primary: !info.studioCopy))
    } else {
      Button("Review & download…") { terms = .download }.buttonStyle(
        StudioAction(primary: !info.studioCopy))
    }
    Button("Read license") { terms = .read }.buttonStyle(.link)
  }

  private func progress(_ info: HelpModelInfo, _ operation: String) -> some View {
    let stage = info.status.work?.stage ?? operation
    let title =
      [
        "verify": "Checking the model", "copy": "Copying from Studio",
        "download": "Downloading the model", "remove": "Removing the model",
      ][stage] ?? "Preparing"
    return HStack {
      if let work = info.status.work, operation != "remove" {
        ProgressView(
          title, value: Double(min(work.bytes, info.model.bytes)), total: Double(info.model.bytes))
        Text(
          Double(work.bytes) / Double(info.model.bytes),
          format: .percent.precision(.fractionLength(0))
        ).monospacedDigit()
      } else {
        ProgressView(title).controlSize(.small)
      }
      Spacer()
      if operation != "remove" { Button("Cancel") { change("help.stop", [:]) } }
    }
  }

  private func editors(_ info: HelpModelInfo) -> some View {
    StudioSection("EDITOR ACCESS") {
      ForEach(Editor.suite) { editor in
        let enabled = info.enabledApps.contains(editor)
        HStack(spacing: 10) {
          Image(systemName: editor.symbol).foregroundStyle(StudioTheme.secondary).frame(width: 20)
          Text(editor.name)
          Spacer()
          if enabled {
            Text("On").foregroundStyle(StudioTheme.active)
            Button("Turn off") { change("help.revoke", ["editor": editor.rawValue]) }
              .accessibilityLabel("Turn off local AI in \(editor.name)").disabled(submitting)
          } else {
            Text("Manual only").foregroundStyle(StudioTheme.secondary)
          }
        }.padding(.horizontal, 14).frame(minHeight: 38)
        if editor != Editor.suite.last { StudioRule() }
      }
    }
  }

  private func refresh() async {
    let ticket = generation
    do {
      let result: HelpModelInfo = try await model.broker.call("help.info")
      guard ticket == generation, !Task.isCancelled else { return }
      info = result
      if problem == "Couldn’t read model settings. Open Hub again to reconnect." { problem = nil }
    } catch {
      if ticket == generation && !Task.isCancelled {
        problem = "Couldn’t read model settings. Open Hub again to reconnect."
      }
    }
  }

  private func change(_ method: String, _ args: [String: Any]) {
    guard !submitting else { return }
    submitting = true
    generation += 1
    problem = nil
    Task {
      defer { submitting = false }
      do { let _: Ack = try await model.broker.call(method, args) } catch {
        problem = error.localizedDescription
      }
      await refresh()
    }
  }
}

private struct ModelTermsView: View {
  let info: HelpModelInfo
  let source: HelpTerms
  let accept: (String) -> Void
  @State private var accepted = false
  @Environment(\.dismiss) private var dismiss
  var body: some View {
    VStack(alignment: .leading, spacing: 12) {
      StudioHeading(info.model.license, info.model.name + " · " + info.model.licensor)
      Text(info.model.summary).fixedSize(horizontal: false, vertical: true)
      ScrollView {
        Text(verbatim: info.licenseText).textSelection(.enabled).frame(
          maxWidth: .infinity, alignment: .leading
        ).padding(12)
      }.frame(minHeight: 160).background(StudioTheme.well, in: RoundedRectangle(cornerRadius: 6))
      if source != .read {
        Toggle("I have read and accept this model license.", isOn: $accepted)
          .disabled(info.operation != nil)
      }
      HStack {
        Button(source == .read ? "Done" : "Cancel") { dismiss() }.keyboardShortcut(.cancelAction)
        Spacer()
        if source != .read {
          Button(source == .studio ? "Copy and verify" : "Download \(info.size)") {
            accept(info.model.licenseSha256)
          }.buttonStyle(StudioAction(primary: true))
            .disabled(
              !accepted || info.status.installed || info.operation != nil
                || (source == .download && info.offline))
        }
      }
    }.padding(22).frame(width: 610, height: 520)
  }
}
