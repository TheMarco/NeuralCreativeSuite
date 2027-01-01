#if os(macOS)
import SwiftUI

/// One instance per help window. Keep the manual usable during every IPC call.
@MainActor @Observable
public final class LocalHelp {
  public private(set) var status: HubHelpClient.Status?
  public private(set) var changing = false
  public private(set) var choosing = false
  public private(set) var issue: String?
  @ObservationIgnored private var change = 0
  @ObservationIgnored private var turn = 0
  @ObservationIgnored private var work: Task<Void, Never>?

  public init() {}
  public var enabled: Bool { status?.ready == true && status?.enabled == true }
  public var title: String {
    if enabled { return "Local AI · On" }
    if status?.enabled == true { return "Local AI · Unavailable" }
    return status?.ready == true ? "Local AI · Off" : "Local AI…"
  }
  public var invite: Bool { status?.available == true && status?.enabled == false }

  public func refresh() async {
    guard !changing else { return }
    change += 1
    let request = change
    let current = await HubHelpClient.status()
    guard request == change, !Task.isCancelled else { return }
    if status != current {
      cancel()
      issue = nil
    }
    status = current
  }

  public func setEnabled(_ desired: Bool) async {
    guard !changing, desired ? status?.ready == true : status?.enabled == true else { return }
    cancel()
    change += 1
    changing = true
    issue = nil
    let updated = await HubHelpClient.setEnabled(desired)
    status = updated
    if updated?.enabled != desired {
      issue = "Couldn’t confirm this change. Check Local AI in Neural Hub."
    }
    changing = false
  }

  public func manage() async {
    guard !changing else { return }
    changing = true
    change += 1
    issue = nil
    if !(await HubHelpClient.openSettings()) {
      issue = "Open Neural Hub from Applications and choose Local AI. You can keep using the manual."
    }
    changing = false
    await refresh()
  }

  public func cancel() {
    turn += 1
    work?.cancel()
    work = nil
    choosing = false
  }

  /// The caller also checks the original answer and document are still current.
  public func choose(_ selection: HubHelpClient.Selection,
                     apply: @escaping @MainActor (Int) -> Void) {
    cancel()
    guard enabled, !changing, selection.candidates.count > 1 else { return }
    let request = turn
    choosing = true
    work = Task { [weak self] in
      let index = await HubHelpClient.choose(selection)
      guard let self, !Task.isCancelled, request == self.turn else { return }
      self.work = nil
      self.choosing = false
      if let index, self.enabled {
        apply(index)
      } else {
        await self.refresh()
      }
    }
  }
}

/// Reused by every native editor. Only the Hub manager can accept terms,
/// copy an earlier download, install the shared model or remove it.
@MainActor
public struct LocalHelpControls: View {
  private let model: LocalHelp
  private let editor: String

  public init(_ model: LocalHelp, editor: String) {
    self.model = model
    self.editor = editor
  }

  public var body: some View {
    VStack(alignment: .leading, spacing: 14) {
      Text("Find the right step with local AI").font(.title2.weight(.semibold))
      Text("Your manual and guides work offline. When an answer has several steps, LFM3 can highlight one to start with. It can pick the wrong step. You stay in control of every edit.")
      Text("Only the question you type and matching guide text go to Neural Hub on this Mac. Leave private details out of the question. No project files or chat history are sent.")
      Divider()
      if let status = model.status {
        if status.ready || status.enabled {
          Toggle("Use local AI in \(editor)", isOn: Binding(
            get: { status.enabled }, set: { value in Task { await model.setEnabled(value) } }))
          Text("This setting applies only to \(editor). Each editor asks separately.")
            .font(.callout).foregroundStyle(.secondary)
        }
        if !status.available {
          Text("This installation needs a compatible Neural Hub runtime. Your manual still works.")
        } else if !status.installed {
          Text("Neural Hub can copy a verified Studio download or download LFM3-1.7B once for all four editors. Allow about 1.1 GB for the shared copy. Review the model license in Hub before setup, then return here to turn it on.")
        } else if !status.ready {
          Text("The shared model is unavailable right now. Check its status in Neural Hub.")
        }
        Text("Inference uses memory and power. Turning it off here keeps the shared files for the other editors. Removing them in Hub affects every editor.")
          .font(.callout).foregroundStyle(.secondary)
        Button(status.installed ? "Manage in Neural Hub…" : "Set up in Neural Hub…") {
          Task { await model.manage() }
        }
      } else {
        Text("Local AI is optional. Open a compatible Neural Hub on this Mac, then check again. The entire manual is available here while Hub is offline.")
      }
      if let issue = model.issue { Text(issue).foregroundStyle(.orange) }
      Button("Check again") { Task { await model.refresh() } }
      if model.changing { ProgressView().controlSize(.small) }
    }
    .fixedSize(horizontal: false, vertical: true)
    .disabled(model.changing)
    .task { await model.refresh() }
  }
}
#endif
