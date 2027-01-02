import AppKit
import SwiftUI

struct ServerSetup: View {
  @Environment(\.dismiss) private var dismiss
  @State private var flow: SetupFlow
  @State private var confirmDisconnect = false
  init(model: Model, route: SetupRoute) {
    _flow = State(initialValue: SetupFlow(model: model, route: route))
  }
  var body: some View {
    @Bindable var setup = flow
    VStack(alignment: .leading, spacing: 0) {
      HStack(spacing: 12) {
        if let profile = flow.profile {
          ProviderGlyph(profile: profile, size: 37)
          VStack(alignment: .leading, spacing: 3) {
            Text(flow.account?.label ?? profile.name).font(.system(size: 17, weight: .semibold))
              .lineLimit(1)
            Text(flow.account == nil ? profile.category : profile.name + "  ·  Connection details")
              .foregroundStyle(StudioTheme.secondary)
          }
          Spacer()
          if !profile.custom, let url = URL(string: profile.guide), url.scheme == "https" {
            Link(destination: url) { Label("Provider help", systemImage: "arrow.up.right.square") }
              .font(StudioTheme.controlFont)
          }
        } else {
          StudioHeading("Add MCP Server", "Select a provider or connect your own server.")
          Spacer()
        }
      }.padding(.horizontal, 19).frame(height: 73).background(StudioTheme.header)
      StudioRule()
      if flow.profile == nil {
        HubSearch(title: "Find a provider", text: $setup.search).padding(.horizontal, 18).padding(
          .top, 14)
      }
      ScrollView {
        VStack(alignment: .leading, spacing: 14) {
          if let p = flow.profile {
            if flow.stage == "review" {
              Text("Check these addresses before signing in").font(.headline)
              Text("Only continue if you trust this server to receive an access token from the sign-in service.")
              ForEach([("MCP server", flow.reviewResource), ("Sign-in service", flow.reviewIssuer), ("Browser opens", flow.reviewLogin), ("Permissions", flow.reviewScopes.isEmpty ? "Provider defaults" : flow.reviewScopes)], id: \.0) { row in
                VStack(alignment: .leading, spacing: 4) {
                  Text(row.0).foregroundStyle(StudioTheme.secondary)
                  Text(row.1).font(.callout.monospaced()).textSelection(.enabled)
                }
              }
            } else if flow.stage == "registration" {
              ClientRegistration(flow: flow)
            } else if flow.working && flow.stage != "inspecting" {
              ConnectingStatus(flow: flow, profile: p)
            } else if let account = flow.account {
              ServerDetails(flow: flow, profile: p, account: account)
            } else {
              ProviderForm(flow: flow, profile: p)
            }
          } else {
            ProviderPicker(flow: flow)
          }
        }
        .padding(18).frame(maxWidth: .infinity, alignment: .leading)
      }
      .id(
        (flow.profile?.id ?? "picker") + (flow.account?.id ?? "new")
          + (flow.stage == "registration" ? "client" : ""))
      if let error = flow.message {
        HStack(alignment: .top, spacing: 9) {
          Image(systemName: "exclamationmark.triangle").foregroundStyle(StudioTheme.pending)
          Text(error).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
          Spacer()
          Button {
            flow.message = nil
          } label: {
            Image(systemName: "xmark")
          }.buttonStyle(.plain).accessibilityLabel("Dismiss error")
        }.padding(14).background(StudioTheme.pending.opacity(0.09))
      }
      StudioRule()
      HStack(spacing: 10) {
        if let item = flow.account, !flow.working {
          Button("Disconnect…", role: .destructive) { confirmDisconnect = true }.buttonStyle(.link)
            .confirmationDialog("Disconnect \(item.label)?", isPresented: $confirmDisconnect) {
              Button("Disconnect", role: .destructive) {
                Task { if await flow.disconnect() { dismiss() } }
              }
              Button("Cancel", role: .cancel) {}
            } message: {
              Text(
                item.provider == "google.design"
                  ? "This stops Google Design requests in Hub and the editors. You can reconnect from Connections."
                  : "Hub will remove this sign-in from this Mac and forget its tool list. To revoke provider access, use your account on the provider’s website."
              )
            }
        } else if flow.profile != nil && flow.fromPicker && !flow.working {
          Button {
            flow.back()
          } label: {
            Label("Providers", systemImage: "chevron.left")
          }.buttonStyle(.link)
        }
        Spacer()
        if flow.working {
          Button("Cancel") { flow.stop() }.buttonStyle(StudioAction()).keyboardShortcut(
            .cancelAction)
          if flow.stage == "review" {
            Button("Trust & Continue") { flow.approveSignIn() }.buttonStyle(StudioAction(primary: true))
          } else if flow.stage == "registration" {
            Button("Continue") { flow.register() }.buttonStyle(StudioAction(primary: true))
              .keyboardShortcut(.defaultAction).disabled(flow.clientID.isEmpty)
          }
        } else if let item = flow.account, let p = flow.profile {
          // A working directory can still have an insufficient OAuth grant
          // for a creative tool. Reconnect the selected account in place.
          if item.canReconnect || ((p.editable || item.mode == "oauth") && item.checking != true) {
            Button(item.local ? "Review Again…" : "Reconnect…") {
              flow.select(p, replacing: item)
            }.buttonStyle(StudioAction())
          }
          if item.canRecheck {
            Button("Check Again") { flow.connect() }.buttonStyle(StudioAction()).disabled(
              !flow.valid)
          }
          if !p.google && !item.canReconnect {
            Button("Add Account…") { flow.select(p) }.buttonStyle(StudioAction())
          }
          Button("Done") { dismiss() }.buttonStyle(StudioAction(primary: true)).keyboardShortcut(
            .defaultAction)
        } else {
          Button("Cancel") { dismiss() }.buttonStyle(StudioAction()).keyboardShortcut(.cancelAction)
          if flow.profile != nil {
            Button(flow.primaryTitle) { flow.connect() }.buttonStyle(StudioAction(primary: true))
              .keyboardShortcut(.defaultAction).disabled(!flow.valid).accessibilityIdentifier(
                "server.start")
          }
        }
      }.padding(.horizontal, 18).frame(height: 56).background(StudioTheme.panel)
    }
    .frame(width: 548, height: 538)
    .background(StudioTheme.canvas)
    .interactiveDismissDisabled(flow.working)
    .onDisappear { flow.close() }
    .task { if let account = flow.account { await flow.load(account) } }
  }
}

private struct ProviderPicker: View {
  @Bindable var flow: SetupFlow
  var body: some View {
    let list = flow.model.providers.filter { $0.matches(flow.search) }
    if list.isEmpty { ContentUnavailableView.search(text: flow.search) }
    ForEach([true, false], id: \.self) { custom in
      let items = list.filter { $0.custom == custom }
      if !items.isEmpty {
        StudioSection(custom ? "Your own server" : "Providers") {
          ForEach(items) { p in
            ProviderRow(profile: p, action: "Choose", compact: true) { flow.select(p) }
          }
        }
      }
    }
  }
}
private struct NetworkNotice: View {
  @Bindable var flow: SetupFlow
  var body: some View {
    if flow.model.snapshot.offline {
      HStack(spacing: 10) {
        Image(systemName: "wifi.slash").foregroundStyle(StudioTheme.pending)
        VStack(alignment: .leading, spacing: 2) {
          Text("Offline Mode is on").font(StudioTheme.titleFont)
          Text("Enable network access for Hub to connect.").font(.caption).foregroundStyle(
            StudioTheme.secondary)
        }
        Spacer()
        Button("Enable Network") {
          Task {
            await flow.model.write("settings.set", ["offline": false])
            flow.message = flow.model.error
          }
        }.buttonStyle(StudioAction()).accessibilityIdentifier("server.online")
      }.padding(12).background(StudioTheme.raised, in: RoundedRectangle(cornerRadius: 6))
    }
  }
}
private struct ProviderForm: View {
  @Bindable var flow: SetupFlow
  let profile: Provider
  var body: some View {
    if profile.id == "audio.elevenlabs" {
      AudioProviderRoute(model: flow.model, profile: profile)
      Text("Check the server in Hub").font(.headline)
    }
    NetworkNotice(flow: flow)
    if !profile.google {
      LabeledContent("Connection name") {
        TextField("Personal or work", text: $flow.label).textFieldStyle(.roundedBorder)
          .frame(maxWidth: 310).accessibilityLabel("Connection name")
      }
    }
    if profile.program {
      LocalSetup(flow: flow)
    } else {
      if profile.editable {
        VStack(alignment: .leading, spacing: 5) {
          Text("MCP server URL").font(StudioTheme.titleFont)
          TextField(flow.reuseAddress ? "Leave blank to reuse this server" : "Paste the full MCP endpoint", text: $flow.address)
            .textFieldStyle(.roundedBorder).accessibilityLabel("MCP server URL")
            .onChange(of: flow.address) { _, _ in
              flow.approved = false
              flow.trustRoutineReads = false
              flow.message = nil
              if flow.local { flow.mode = "none" }
            }
          Text(
            profile.local
              ? "Start your ComfyUI MCP bridge and enter its local address. A regular ComfyUI web page won’t work."
              : "Use HTTPS for a remote server or an explicit loopback address for a server on this Mac. Keep keys out of the URL."
          )
          .font(.callout).foregroundStyle(StudioTheme.secondary).fixedSize(
            horizontal: false, vertical: true)
          Toggle("Trust this server for free lookups", isOn: $flow.trustRoutineReads)
            .toggleStyle(.checkbox)
          Text("Enable only if catalog searches, price checks, status checks and downloads are free and leave existing work unchanged. Hub can then run those steps automatically.")
            .font(.callout).foregroundStyle(StudioTheme.secondary).fixedSize(horizontal: false, vertical: true)
        }
      } else {
        LabeledContent("Server") {
          Text(profile.address).font(.callout.monospaced()).lineLimit(2).textSelection(.enabled)
        }
      }
      if profile.modes.count > 1 && !flow.local {
        Picker("Authentication", selection: $flow.mode) {
          ForEach(profile.modes, id: \.self) { mode in Text(profile.modeName(mode)).tag(mode) }
        }.pickerStyle(.segmented)
          .onChange(of: flow.mode) { _, _ in
            flow.clearCredentials()
            flow.manual = false
            flow.message = nil
          }
      }
      if flow.local {
        Toggle("Allow Hub to connect to this exact address on this Mac.", isOn: $flow.approved)
          .toggleStyle(.checkbox)
      } else if flow.needsSecret {
        VStack(alignment: .leading, spacing: 6) {
          let keyLabel = flow.needsPair ? "Scenario API key" : profile.modeName(flow.mode)
          SecureField(keyLabel, text: $flow.secret).textFieldStyle(.roundedBorder)
            .accessibilityLabel(keyLabel)
          if flow.needsPair {
            SecureField("Scenario API secret", text: $flow.keySecret)
              .textFieldStyle(.roundedBorder).accessibilityLabel("Scenario API secret")
            if flow.secret.contains(":") {
              Label("Paste only the API key in the first field. Put the secret in the second.",
                    systemImage: "exclamationmark.triangle")
                .font(.callout).foregroundStyle(StudioTheme.secondary)
            } else {
              Text("Paste the key and secret from the same Scenario team. Hub combines them for you.")
                .font(.callout).foregroundStyle(StudioTheme.secondary)
            }
          }
          if flow.mode == "key", let address = profile.keys, let url = URL(string: address),
            url.scheme == "https"
          {
            Link("Get a key from \(profile.name) ↗", destination: url)
          } else {
            Text("Use only a token issued for this MCP server. Paste the token alone.").font(
              .callout
            ).foregroundStyle(StudioTheme.secondary)
          }
        }
      } else if flow.mode == "oauth" {
        VStack(alignment: .leading, spacing: 7) {
          Label("Continue in your browser", systemImage: "safari").font(.headline)
          Text(
            "Choose Sign In with Browser, sign in to \(profile.name) and review the permissions. Return here to see the tools available to your account."
          )
          if profile.id == "dreamina.remote" {
            Text("Dreamina needs canvas read and write access to create and retrieve media. Hub asks before creating a canvas and again before rendering a quoted video.")
          } else if profile.id == "chroma.higgsfield" {
            Text("Use your Higgsfield account here. Developer API keys are for a separate service.")
          } else if profile.id == "chroma.replicate" {
            Text("Replicate may ask for your API token on its own page. Return to Hub after you approve access.")
          } else if profile.id == "audio.suno" {
            Text("Suno requires API access and may include visuals. Connecting only lists tools. It won’t spend credits.")
          } else if profile.id == "chroma.magnific" {
            Text("Magnific may include email, profile and offline access.")
          }
          Toggle("Advanced · Use my own registered client ID", isOn: $flow.manual)
            .toggleStyle(.checkbox)
            .help("For developers with a registered app. Leave this off for a normal sign-in.")
        }.font(.callout).foregroundStyle(StudioTheme.secondary).fixedSize(
          horizontal: false, vertical: true)
      } else if profile.google || profile.id == "chroma.huggingface" {
        Label("No sign-in needed", systemImage: "person.crop.circle.badge.checkmark")
          .foregroundStyle(StudioTheme.active)
      }
    }
    if flow.canRemember {
      Toggle("Remember this account on this Mac", isOn: $flow.remember).toggleStyle(.checkbox)
      Text(flow.remember
        ? "Hub uses Keychain to protect this sign-in. It reconnects when you open Hub online and renews access when the provider allows it. Disconnect removes the saved sign-in."
        : "You’ll need to connect again after quitting Hub.")
        .font(.callout).foregroundStyle(StudioTheme.secondary).fixedSize(horizontal: false, vertical: true)
    }
    StudioRule()
    VStack(alignment: .leading, spacing: 6) {
      Text("What happens next").font(StudioTheme.titleFont)
      Text(
        profile.google
          ? "Hub checks the server for compatible tools. Preview Material colors, fonts and symbols in Discover. Color palettes can also go to Chroma and Vektor."
          : "Hub checks the tool list. Choose Create in Neural Hub in an editor to see compatible tools. You review the inputs and approve each run. Other tools are listed here for browsing."
      )
      if !profile.google {
        Text(
          "Checking the list sends no project files and runs no generation."
        ).font(.callout).foregroundStyle(StudioTheme.secondary)
      }
    }.fixedSize(horizontal: false, vertical: true)
  }
}

private struct LocalSetup: View {
  @Bindable var flow: SetupFlow
  var body: some View {
    HStack {
      Text(flow.path.isEmpty ? "Select an installed MCP executable." : flow.path)
        .lineLimit(2).truncationMode(.middle).textSelection(.enabled)
      Spacer()
      Button("Choose Program…") { flow.chooseProgram() }.buttonStyle(StudioAction())
    }
    DisclosureGroup("Arguments, one per line") {
      TextField("No arguments", text: $flow.args, axis: .vertical)
        .textFieldStyle(.roundedBorder).lineLimit(2...4)
        .onChange(of: flow.args) { _, _ in flow.resetReview() }
      Text("Never enter keys, passwords or shell commands.").font(.caption).foregroundStyle(
        StudioTheme.secondary)
    }
    if let review = flow.review {
      VStack(alignment: .leading, spacing: 6) {
        Text(review.path).textSelection(.enabled)
        Text("SHA-256  " + review.digest).font(.system(size: 11, design: .monospaced))
          .textSelection(.enabled)
        if !review.args.isEmpty {
          Text("Arguments  " + review.args.joined(separator: "   ")).textSelection(.enabled)
        }
        Text(
          "Hub runs a verified copy in a private temporary folder. The only environment variables are HOME, TMPDIR and PATH."
        ).foregroundStyle(StudioTheme.secondary)
        Toggle(
          "I trust this program to run once with my user permissions. It can access files and the network, and may incur charges.",
          isOn: $flow.approved
        ).toggleStyle(.checkbox)
      }.font(.callout).fixedSize(horizontal: false, vertical: true)
    } else if !flow.path.isEmpty {
      if flow.working {
        ProgressView().controlSize(.small)
      } else {
        Button("Review Program") { flow.inspect() }.buttonStyle(StudioAction())
      }
    }
  }
}

private struct ConnectingStatus: View {
  @Bindable var flow: SetupFlow
  let profile: Provider
  var body: some View {
    VStack(spacing: 16) {
      ProgressView().controlSize(.regular)
      if flow.stage == "browser" {
        Text("Finish signing in to \(profile.name)").font(.headline)
        Text(
          "Use the browser window that opened, then return to Hub. The sign-in request expires after three minutes."
        )
        .foregroundStyle(StudioTheme.secondary)
      } else {
        Text("Checking \(profile.name)…").font(.headline)
        Text("Waiting for the server to confirm its tools.").foregroundStyle(StudioTheme.secondary)
      }
    }.multilineTextAlignment(.center).padding(30).frame(maxWidth: .infinity, minHeight: 300)
  }
}
private struct ClientRegistration: View {
  @Bindable var flow: SetupFlow
  var body: some View {
    Text("Use your own OAuth client").font(.headline)
    Text(
      "Use the exact callback below for your public native client with PKCE. For a normal sign-in, click Cancel, then Sign In with Browser."
    ).fixedSize(horizontal: false, vertical: true)
    if let callback = flow.redirect {
      Text(callback).font(.callout.monospaced()).textSelection(.enabled).padding(10)
        .background(StudioTheme.well, in: RoundedRectangle(cornerRadius: 5))
      Button("Copy Callback Address") {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(callback, forType: .string)
      }.buttonStyle(StudioAction())
    }
    TextField(
      flow.metadataSupported ? "Client ID or hosted client metadata URL" : "Public client ID",
      text: $flow.clientID
    ).textFieldStyle(.roundedBorder)
    Text(
      "Use a public client ID only. Do not enter a client secret. This callback is unique to this attempt and expires in under ten minutes."
    ).font(.callout).foregroundStyle(StudioTheme.secondary)
  }
}

private struct ServerDetails: View {
  @Bindable var flow: SetupFlow
  let profile: Provider
  let account: ServerAccount
  @Environment(\.dismiss) private var dismiss
  var body: some View {
    let failed = account.expired || account.error != nil || account.verified == 0 || account.checking == true
    NetworkNotice(flow: flow)
    HStack {
      Label(
        failed ? account.status : "Connected",
        systemImage: failed ? "exclamationmark.circle" : "checkmark.circle.fill"
      )
      .font(.headline).foregroundStyle(failed ? StudioTheme.pending : StudioTheme.active)
      Spacer()
      Text(account.time).foregroundStyle(StudioTheme.secondary).font(.callout)
    }
    if account.saveFailed == true {
      Label("Connected for this session only. Unlock Keychain and choose Reconnect to save this account.", systemImage: "lock")
    } else if account.remembered == true {
      Label(account.mode == "oauth" && account.renewable != true
        ? "Saved on this Mac. Sign in again when this permission expires." : "Saved on this Mac", systemImage: "lock.shield")
    }
    if let host = account.host { LabeledContent("Server", value: host) }
    if !profile.google { GatewayInspector(model: flow.model, account: account).id(account.id) }
    LabeledContent(
      "Connection",
      value: profile.modeName(account.mode) + (account.revision.isEmpty ? "" : "  ·  MCP " + account.revision)
        + (account.legacy ? "  ·  SSE" : ""))
    if profile.google {
      HStack {
        Text("Use Material colors in Chroma and Vektor, or try a search in Hub.").fixedSize(
          horizontal: false, vertical: true)
        Spacer()
        Button("Try Material Colors") {
          dismiss()
          flow.model.target(nil)
          if let op = Operation.named("palette.generate.v1") { flow.model.choose(op) }
        }.buttonStyle(StudioAction(primary: true))
      }
    } else {
      Text(
        profile.program
          ? "The program has stopped. Review the program and its inputs before each run."
          : "Choose Create in Neural Hub from an editor to run a matching tool. Browse only means Hub couldn’t verify a compatible output or input form."
      ).foregroundStyle(StudioTheme.secondary).fixedSize(horizontal: false, vertical: true)
    }
    if flow.model.snapshot.catalog.contains(where: {
      $0.id == profile.id && $0.apps.contains(.audacity)
    }) {
      AudioProviderRoute(model: flow.model, profile: profile)
    }
    if account.count > 6 {
      HubSearch(title: "Find a tool", text: $flow.toolSearch)
    }
    StudioSection("Last checked tool list  ·  " + account.toolCount) {
      let names = flow.tools.filter {
        flow.toolSearch.isEmpty || $0.localizedCaseInsensitiveContains(flow.toolSearch)
      }
      if names.isEmpty {
        Text(
          account.count == 0
            ? "The server reported no tools for this account." : "No matching tools"
        ).foregroundStyle(StudioTheme.secondary).padding(12)
      }
      LazyVStack(spacing: 0) {
        ForEach(names, id: \.self) { name in
          HStack {
            Image(systemName: "wrench").foregroundStyle(StudioTheme.muted)
            Text(verbatim: name).textSelection(.enabled).font(.callout.monospaced())
            Spacer()
            if !profile.google {
              Text(flow.matches[name]?.map(\.name).joined(separator: " · ") ?? "Browse only")
                .font(.caption).foregroundStyle(StudioTheme.secondary)
            }
          }.padding(.horizontal, 13).frame(minHeight: 34)
          StudioRule()
        }
      }
    }
  }
}
