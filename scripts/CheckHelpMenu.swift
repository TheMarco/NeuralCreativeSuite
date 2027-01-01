// Exercise SwiftUI's actual Help menu without a project, window or provider.
import NeuralHub
import SwiftUI

@main
struct CheckHelpMenu: App {
  private let owned = CommandLine.arguments.contains("--editor-manual")
  init() {
    DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(500)) {
      guard let menu = NSApp.helpMenu else {
        FileHandle.standardError.write(Data("No Help menu\n".utf8))
        exit(1)
      }
      let titles = menu.items.map(\.title)
      let keys = menu.items.filter {
        $0.keyEquivalent == "?" && $0.keyEquivalentModifierMask.contains(.command)
      }
      let required = ["Ask NeuralChroma…", "NeuralChroma Help", "Neural Hub Help"]
      guard required.allSatisfy({ text in titles.filter { $0 == text }.count == 1 }),
        keys.map(\.title) == ["NeuralChroma Help"]
      else {
        FileHandle.standardError.write(Data("Unexpected Help menu \(titles), keys \(keys)\n".utf8))
        exit(1)
      }
      print("One Ask, editor manual (Command-?) and Hub manual in the native Help menu")
      exit(0)
    }
  }

  var body: some Scene {
    Settings { EmptyView() }
      .commands {
        if owned {
          // Studio and Vektor supply their own manual commands.
          CommandGroup(replacing: .help) {
            Button("Ask NeuralChroma…") {}
            Button("NeuralChroma Help") {}.keyboardShortcut("?", modifiers: .command)
          }
          HubConnectionCommands()
        } else {
          // Chroma and Audacity Studio let the SDK supply the manual.
          HubConnectionCommands(manual: .chroma)
          CommandGroup(before: .help) { Button("Ask NeuralChroma…") {} }
        }
      }
  }
}
