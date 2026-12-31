import SwiftUI

/// Which version this is, how long it opens, and what went wrong in it.
struct VersionPage: View {
    let goBack: () -> Void
    private let reports = Reports.shared
    @State private var file: URL?
    @Environment(\.measures) private var measures

    static var number: String { Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "" }

    var body: some View {
        NamedPage(name: tr("This version"), goBack: goBack, limit: 640) {
            Card {
                Line(text: tr("Version"), icon: .info, value: Self.number, opens: false)
                if let end = Signing.end {
                    Rule()
                    Line(text: tr("Opens until"), icon: .clock, value: end.formatted(date: .long, time: .omitted), opens: false)
                }
                Rule()
                NavigationLink(value: SettingsStep.acknowledgements) { Line(text: tr("Acknowledgements"), icon: .doc) }.buttonStyle(.press)
                Rule()
                NavigationLink(value: SettingsStep.hdrFrames) { HDRFramesLine() }.buttonStyle(.press)
            }
            #if os(macOS)
            UpdateLine()
            #else
            NewVersionLine()
            #endif
            if Signing.end != nil { Remark(tr("After that day it opens again once a newly signed version is installed over it. Nothing of yours gets lost.")) }
            HomeSection(name: tr("Crashes")) {
                if reports.all.isEmpty {
                    Remark(tr("None so far. If it ever crashes or stands still, that is noted here, and stays on this device until you share it."))
                } else {
                    VStack(alignment: .leading, spacing: 14) {
                        Card {
                            ForEach(reports.all) { report in
                                if report.id != reports.all.first?.id { Rule() }
                                ReportLine(report: report)
                            }
                        }
                        HStack(spacing: 10) {
                            if let file { ShareLink(item: file) { Caption(tr("Share"), .send, size: 20) }.buttonStyle(.theme(.main, height: 46, padding: 18)) }
                            Button("Clear") { reports.clear() }.buttonStyle(.theme(.quiet, height: 46, padding: 18))
                        }
                        .padding(.horizontal, measures.margin)
                        Remark(tr("What is shared says where in the app it happened, on what device and which version. It names nothing that you watched."))
                    }
                }
            }
        }
        .task(id: reports.all) { file = reports.all.isEmpty ? nil : reports.export() }
    }
}

/// Separate view so live frame-collection progress updates only this row.
private struct HDRFramesLine: View {
    var body: some View {
        let collector = HDRFrameCollector.shared
        let value: String = if let job = collector.job {
            job.summary
        } else if collector.saved.isEmpty {
            ""          // not looked at before their page is opened
        } else {
            collector.saved.count == 1 ? "1 film" : "\(collector.saved.count) films"
        }
        Line(text: "HDR training frames", icon: .picture, value: value)
    }
}

private struct ReportLine: View {
    let report: Report
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(report.kind == .crash ? tr("It crashed") : tr("It stood still")).lettering(16, .medium).foregroundStyle(theme.text)
            Text([report.date.formatted(date: .abbreviated, time: .omitted), tr("version \(report.version)"), report.reason].filter { !$0.isEmpty }.joined(separator: ", "))
                .lettering(13).foregroundStyle(theme.muted).lineLimit(3)
        }
        .frame(maxWidth: .infinity, minHeight: 54, alignment: .leading)
        .padding(.horizontal, 14).padding(.vertical, 8)
        .accessibilityElement(children: .combine)
    }
}
