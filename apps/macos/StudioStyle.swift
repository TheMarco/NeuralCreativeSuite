import AppKit
import SwiftUI

// Match the calibrated panel hierarchy of Audacity and OVP, and the
// selection color used by both design editors.
enum StudioTheme {
  private static func pair(_ dark: UInt32, _ light: UInt32) -> Color {
    Color(
      nsColor: NSColor(name: nil) { appearance in
        let hex = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? dark : light
        return NSColor(
          srgbRed: CGFloat(hex >> 16) / 255, green: CGFloat(hex >> 8 & 255) / 255,
          blue: CGFloat(hex & 255) / 255, alpha: 1)
      })
  }
  static let canvas = pair(0x16171a, 0xe7eaf0)
  static let well = pair(0x111215, 0xfafafd)
  static let panel = pair(0x1e1f23, 0xf5f6f9)
  static let header = pair(0x232429, 0xedeef3)
  static let raised = pair(0x292a30, 0xffffff)
  static let control = pair(0x34353e, 0xdfe2e9)
  static let border = pair(0x0e0f11, 0xbcc2cc)
  static let line = Color.primary.opacity(0.09)
  static let accent = pair(0xb8a6ff, 0x6440cc)
  static let onAccent = pair(0x191623, 0xffffff)
  static let active = pair(0x80d8b7, 0x00674d)
  static let pending = pair(0xf6c573, 0x825000)
  static let secondary = pair(0xb7b8c2, 0x414957)
  static let muted = pair(0x989ba9, 0x545e70)
  static let controlFont = Font.system(size: 12, weight: .medium)
  static let captionFont = Font.system(size: 11, weight: .medium)
  static let titleFont = Font.system(size: 12, weight: .semibold)
}

struct StudioAction: ButtonStyle {
  var primary = false
  @Environment(\.isEnabled) private var enabled
  func makeBody(configuration: Configuration) -> some View {
    configuration.label
      .font(StudioTheme.titleFont)
      .padding(.horizontal, 11)
      .frame(minHeight: 28)
      .foregroundStyle(primary ? StudioTheme.onAccent : Color.primary)
      .background(
        primary ? StudioTheme.accent : StudioTheme.control, in: RoundedRectangle(cornerRadius: 5)
      )
      .overlay(RoundedRectangle(cornerRadius: 5).stroke(StudioTheme.line).allowsHitTesting(false))
      .contentShape(Rectangle())
      .opacity(!enabled ? 0.45 : configuration.isPressed ? 0.68 : 1)
  }
}

struct StudioHeading: View {
  let title: String
  let subtitle: String
  init(_ title: String, _ subtitle: String) {
    self.title = title
    self.subtitle = subtitle
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 5) {
      Text(title).font(.system(size: 20, weight: .semibold)).tracking(-0.45)
        .accessibilityAddTraits(.isHeader)
      Text(subtitle).lineSpacing(2).foregroundStyle(StudioTheme.secondary)
        .fixedSize(horizontal: false, vertical: true)
    }
  }
}

struct StudioSection<Content: View>: View {
  let title: String
  @ViewBuilder let content: Content
  init(_ title: String, @ViewBuilder content: () -> Content) {
    self.title = title
    self.content = content()
  }
  var body: some View {
    VStack(alignment: .leading, spacing: 0) {
      Text(title).font(StudioTheme.titleFont).foregroundStyle(StudioTheme.secondary)
        .accessibilityAddTraits(.isHeader).padding(.horizontal, 14)
        .frame(maxWidth: .infinity, minHeight: 32, alignment: .leading).background(
          StudioTheme.header)
      StudioRule()
      content
    }
    .background(StudioTheme.panel)
    .clipShape(RoundedRectangle(cornerRadius: 7))
    .overlay(RoundedRectangle(cornerRadius: 7).stroke(StudioTheme.line).allowsHitTesting(false))
  }
}

struct StudioRule: View {
  var body: some View {
    Rectangle().fill(StudioTheme.line).frame(height: 1).allowsHitTesting(false)
  }
}
