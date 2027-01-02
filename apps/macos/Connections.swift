import AppKit
import SwiftUI

struct Connections: View {
  @Bindable var model: Model
  var body: some View {
    if let editor = model.accessEditor {
      EditorAccess(model: model, editor: editor).id(editor)
    } else {
      ServerDirectory(model: model)
    }
  }
}

private struct ServerDirectory: View {
  @Bindable var model: Model
  @State private var removal: UnavailableSignIns?
  var body: some View {
    let connectedIDs = Set(model.accounts.map(\.provider))
    let profiles = model.providers.filter {
      !$0.custom && !connectedIDs.contains($0.id) && $0.matches(model.serverSearch)
    }
    let active = model.accounts.filter { account in
      model.serverSearch.isEmpty
        || model.provider(account.provider)?.matches(model.serverSearch) == true
        || account.label.localizedCaseInsensitiveContains(model.serverSearch)
    }
    VStack(alignment: .leading, spacing: 0) {
      HStack(alignment: .top, spacing: 14) {
        StudioHeading(
          "MCP servers",
          "Choose a provider below to connect. For a server URL or local program, use Add MCP Server."
        )
        Spacer(minLength: 0)
        HubSearch(title: "Find a provider", text: $model.serverSearch).frame(width: 185)
      }.padding(.horizontal, 21).padding(.vertical, 17)
      StudioRule()
      ScrollView {
        VStack(alignment: .leading, spacing: 15) {
          if let lost = model.snapshot.serverLost {
            Label("Hub couldn’t open \(lost.count) saved sign-in(s). Check your login keychain before removing them.", systemImage: "lock.trianglebadge.exclamationmark")
            Button("Remove Unreadable Sign-ins…") { removal = lost }
              .confirmationDialog("Remove unreadable sign-ins from this Mac?", isPresented: Binding(
                get: { removal != nil }, set: { if !$0 { removal = nil } }), presenting: removal) { selected in
                  Button("Remove", role: .destructive) {
                    Task { await model.write("servers.forgetUnavailable", ["confirmation": selected.confirmation]) }
                  }
                  Button("Cancel", role: .cancel) {}
                } message: { _ in
                  Text("You’ll need to sign in to those services again. Working connections stay in place.")
                }
          }
          if model.snapshot.serverVaultLocked == true {
            Label("Some saved sign-ins are locked or unavailable. Unlock your login keychain and reopen Hub.", systemImage: "lock")
              .foregroundStyle(StudioTheme.pending)
          }
          if !active.isEmpty {
            StudioSection("Your connections") {
              ForEach(active) { account in
                if let profile = model.provider(account.provider) {
                  ProviderRow(profile: profile, account: account, action: "Manage") {
                    model.addServer(profile.id, account: account)
                  }
                }
              }
            }
          }
          if !profiles.isEmpty {
            StudioSection("Providers  ·  \(profiles.count)") {
              ForEach(profiles) { profile in
                ProviderRow(profile: profile, action: profile.local ? "Set up…" : "Connect…") {
                  model.addServer(profile.id)
                }
              }
            }
          } else if !model.connected {
            HStack(spacing: 10) {
              if model.error == nil { ProgressView().controlSize(.small) }
              Text(
                model.error == nil
                  ? "Opening the provider list…" : "Hub couldn’t reach the local service.")
              Spacer()
              if model.error != nil {
                Button("Try Again") { Task { await model.refresh() } }.buttonStyle(StudioAction())
              }
            }.padding()
          } else if model.providers.isEmpty {
            Text("This Hub service is out of date. Quit Hub and reopen the matching application.")
              .foregroundStyle(StudioTheme.pending)
          } else if active.isEmpty {
            ContentUnavailableView {
              Label("No providers found", systemImage: "magnifyingglass")
            } description: {
              Text("Clear your search or add a server by URL.")
            } actions: {
              Button("Clear Search") { model.serverSearch = "" }
              Button("Add Server URL…") { model.addServer("custom.http") }
            }
          }
          if model.serverSearch.isEmpty {
            StudioSection("Your own server") {
              ForEach(model.providers.filter(\.custom)) { profile in
                ProviderRow(profile: profile, action: "Set up…") { model.addServer(profile.id) }
              }
            }
          }
        }.padding(.horizontal, 20).padding(.vertical, 15).frame(maxWidth: 1080)
      }
      StudioRule()
      HStack(spacing: 8) {
        Image(systemName: "sidebar.left").foregroundStyle(StudioTheme.muted)
        Text("Select an editor on the left to manage its access.").foregroundStyle(
          StudioTheme.secondary)
        Spacer()
        Button("How to use Hub") { model.showHelp = true }.buttonStyle(.link)
      }.font(StudioTheme.controlFont).padding(.horizontal, 20).frame(minHeight: 39).background(
        StudioTheme.panel)
    }
  }
}

struct ProviderRow: View {
  let profile: Provider
  var account: ServerAccount?
  let action: String
  var compact = false
  var editor: Editor?
  private func summary(for editor: Editor) -> String {
    guard let account else {
      switch editor {
      case .audacity: return "Audio"
      case .vektor: return "SVG artwork"
      case .chroma: return "Images"
      default: return profile.category
      }
    }
    let n = account.editorTools?[editor.id] ?? 0
    let info = n > 0 ? "\(n) compatible tool\(n == 1 ? "" : "s")" : "No supported creation tools"
    return [account.host, info].compactMap { $0 }.joined(separator: " · ")
  }
  let select: () -> Void
  @State private var hovered = false
  var body: some View {
    Button(action: select) {
      HStack(spacing: 11) {
        ProviderGlyph(profile: profile, size: compact ? 26 : 30)
        VStack(alignment: .leading, spacing: 2) {
          Text(account?.label ?? profile.name).font(.system(size: 13, weight: .semibold)).lineLimit(
            1)
          if !compact {
            Text(
              editor.map { summary(for: $0) } ?? account.map { a in
                a.label == profile.name
                  ? a.host ?? profile.category
                  : profile.name + "  ·  " + (a.host ?? profile.category)
              } ?? profile.category
            )
            .font(.system(size: 11.5)).foregroundStyle(StudioTheme.secondary).lineLimit(1)
          }
        }
        Spacer(minLength: 6)
        if let account {
          Label(
            editor != nil && !account.expired && account.error == nil && account.verified > 0 && account.checking != true && account.saveFailed != true ? "Connected" : account.status,
            systemImage: account.expired || account.error != nil
              ? "exclamationmark.circle" : "checkmark.circle"
          )
          .foregroundStyle(
            account.expired || account.error != nil ? StudioTheme.pending : StudioTheme.active
          )
          .font(StudioTheme.controlFont)
        } else {
          Text(profile.authentication).font(StudioTheme.controlFont).foregroundStyle(
            StudioTheme.muted)
        }
        Text(action).font(StudioTheme.titleFont)
          .foregroundStyle(hovered ? StudioTheme.onAccent : Color.primary)
          .frame(minWidth: compact ? 60 : 88, minHeight: 25)
          .background(
            hovered ? StudioTheme.accent : StudioTheme.control,
            in: RoundedRectangle(cornerRadius: 5))
      }
      .padding(.horizontal, 13).frame(maxWidth: .infinity, minHeight: compact ? 40 : 51)
      .background(hovered ? StudioTheme.accent.opacity(0.055) : .clear)
      .overlay(alignment: .bottom) { StudioRule().padding(.leading, compact ? 50 : 54) }
      .contentShape(Rectangle())
    }
    .buttonStyle(.plain).onHover { hovered = $0 }
    .accessibilityLabel(
      action.replacingOccurrences(of: "…", with: "") + " " + (account?.label ?? profile.name)
    )
    .accessibilityValue(account?.status ?? profile.authentication)
    .accessibilityIdentifier(account == nil ? "connect." + profile.id : "manage." + profile.id)
  }
}

private struct EditorAccess: View {
  @Bindable var model: Model
  let editor: Editor
  var body: some View {
    ScrollView {
      VStack(alignment: .leading, spacing: 18) {
        HStack {
          Button {
            model.go(.connections)
          } label: {
            Label("All MCP servers", systemImage: "chevron.left")
          }.buttonStyle(.link)
          Spacer()
          OpenEditorButton(model: model, editor: editor)
        }
        StudioHeading(editor.name, editor.receives)
        StudioSection("Create from this editor") {
          VStack(alignment: .leading, spacing: 9) {
            StepText(number: 1, text: editor.entry)
            StepText(number: 2, text: "Choose Create in Neural Hub… and pick a tool.")
            StepText(
              number: 3,
              text:
                "For a provider, choose Review request and Run once. For a built-in tool, click Create for Review. Review the result in \(editor.name)."
            )
            if editor == .audacity {
              Label(
                "Mac Voices is built into Audacity Studio. It needs no server here.",
                systemImage: "waveform"
              ).foregroundStyle(StudioTheme.secondary)
            }
          }.padding(15).frame(maxWidth: .infinity, alignment: .leading)
        }
        StudioSection("Editor access") {
          ForEach(model.snapshot.connections.filter { $0.eligible.contains(editor) }) {
            connection in
            if let op = Operation.named(connection.operation) {
              HStack(spacing: 11) {
                Image(systemName: op.symbol).frame(width: 24).foregroundStyle(StudioTheme.accent)
                VStack(alignment: .leading, spacing: 3) {
                  Text(op.name).font(.headline)
                  Text(op.id.hasPrefix("mcp.") ? "Ask before each run" : op.remote ? "Google Design" : "On this Mac").font(.caption).foregroundStyle(
                    StudioTheme.secondary)
                }
                Spacer()
                if op.remote && model.snapshot.googleDisabled == true {
                  Button("Reconnect Google Design…") { model.addServer("google.design") }
                    .buttonStyle(StudioAction())
                } else {
                  if op.remote && connection.apps.contains(editor) {
                    Text(
                      connection.remembered.contains(editor)
                        ? "Allowed without asking" : "Ask before sending"
                    ).foregroundStyle(StudioTheme.muted).font(.caption)
                  }
                  Toggle(
                    "Allow \(op.name) in \(editor.name)",
                    isOn: Binding(
                      get: { connection.apps.contains(editor) },
                      set: { enabled in
                        Task {
                          await model.write(
                            "grants.set",
                            [
                              "connectionId": connection.id, "app": editor.id,
                              "expectedEpoch": connection.epoch, "enabled": enabled,
                            ])
                        }
                      })
                  ).labelsHidden().toggleStyle(.switch).controlSize(.small)
                }
              }.padding(.horizontal, 13).frame(minHeight: 53)
              StudioRule()
            }
          }
        }
        Text(
          "Turning a tool off stops new requests and pending deliveries. Items already in a project stay there. Only tools with a compatible editor action appear here."
        ).font(.callout).foregroundStyle(StudioTheme.secondary)
        let known = model.providers.filter { p in
          !p.google && !p.custom && model.snapshot.catalog.contains { $0.id == p.id && $0.apps.contains(editor) }
        }
        let connected = model.accounts.filter { a in
          (a.editorTools?[editor.id] ?? 0) > 0 || known.contains { $0.id == a.provider }
        }
        let available = known.filter { p in !connected.contains { $0.provider == p.id } }
        if !connected.isEmpty {
          StudioSection("Connected providers") {
            ForEach(connected) { account in
              if let p = model.provider(account.provider) {
                ProviderRow(profile: p, account: account, action: "Manage", editor: editor) {
                  model.addServer(p.id, account: account)
                }
              }
            }
          }
          Text("Create in Neural Hub shows tools that can send a compatible file back. Other tools are available to browse in Connections.")
            .font(.callout).foregroundStyle(StudioTheme.secondary)
        }
        if !available.isEmpty {
          StudioSection("More providers to connect") {
            ForEach(available) { p in
              ProviderRow(profile: p, action: "Connect…", editor: editor) { model.addServer(p.id) }
            }
          }
        }
      }.padding(20).frame(maxWidth: 1080)
    }
  }
}
struct StepText: View {
  let number: Int
  let text: String
  var body: some View {
    HStack(alignment: .firstTextBaseline, spacing: 9) {
      Text(String(number)).font(StudioTheme.titleFont).foregroundStyle(StudioTheme.accent).frame(
        width: 20, height: 20
      ).background(StudioTheme.accent.opacity(0.12), in: Circle())
      Text(text).fixedSize(horizontal: false, vertical: true)
    }
  }
}
struct HubGuide: View {
  @Bindable var model: Model
  @Environment(\.dismiss) var dismiss
  var body: some View {
    VStack(alignment: .leading, spacing: 18) {
      StudioHeading(
        "Getting started",
        "Choose Apps to install, open or update an editor. Choose Connections to set up the services your editors use."
      )
      StudioSection("Connect an MCP server") {
        VStack(alignment: .leading, spacing: 10) {
          StepText(
            number: 1,
            text:
              "Open Connections and click Connect beside a provider. Choose Add MCP Server if you have your own URL or program."
          )
          StepText(
            number: 2,
            text:
              "Follow the sign-in steps. Hub checks which tools the server offers without running them."
          )
          StepText(
            number: 3,
            text:
              "Open Manage to see the tool list and which actions are available in your editors.")
        }.padding(14).frame(maxWidth: .infinity, alignment: .leading)
      }
      StudioSection("Make something") {
        VStack(alignment: .leading, spacing: 10) {
          Text(
            "Use Discover to browse by task. To put the result in a project, start with Create in Neural Hub… in the editor. Select an editor on the left for its exact menu and permissions."
          )
          Text(
            "Activity tracks requests. Settings controls network access, storage and appearance."
          ).foregroundStyle(StudioTheme.secondary)
        }.padding(14).fixedSize(horizontal: false, vertical: true)
      }
      HStack {
        Button("Show Apps") {
          dismiss()
          model.go(.apps)
        }.buttonStyle(StudioAction())
        Button("Browse by Task") {
          dismiss()
          model.target(nil)
        }.buttonStyle(StudioAction())
        Spacer()
        Button("Done") { dismiss() }.keyboardShortcut(.cancelAction).buttonStyle(StudioAction())
        Button("Show Connections") {
          dismiss()
          model.go(.connections)
        }.keyboardShortcut(.defaultAction).buttonStyle(StudioAction(primary: true))
      }
    }.padding(22).frame(width: 525).background(StudioTheme.canvas)
  }
}
