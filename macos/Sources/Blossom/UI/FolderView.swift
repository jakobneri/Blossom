import SwiftUI

struct FolderView: View {
    let path: String
    @Binding var toastMessage: String?

    @Environment(AppContainer.self) private var container
    @Environment(AppNavigation.self) private var nav
    @Environment(BlossomTheme.self) private var theme

    @State private var listing: FolderListing?
    @State private var isLoading = false
    @State private var errorMessage: String?

    private var titleText: String {
        if path.isEmpty { return L10n.string("folder.root") }
        return path.split(separator: "/").last.map(String.init) ?? path
    }

    var body: some View {
        Group {
            if let listing {
                CardList {
                    if !path.isEmpty {
                        Text(path)
                            .font(.caption)
                            .foregroundStyle(theme.muted)
                            .padding(.leading, 14)
                    }

                    if !listing.folders.isEmpty {
                        CardSection {
                            ForEach(Array(listing.folders.enumerated()), id: \.element.id) { index, folder in
                                CardLink(
                                    route: .folder(folder.path),
                                    showsDivider: index < listing.folders.count - 1
                                ) {
                                    folderRow(folder)
                                }
                            }
                        }
                    }

                    if !listing.notes.isEmpty {
                        CardSection {
                            ForEach(Array(listing.notes.enumerated()), id: \.element.id) { index, note in
                                CardLink(
                                    route: .note(note.id),
                                    showsDivider: index < listing.notes.count - 1
                                ) {
                                    noteRow(note)
                                }
                            }
                        }
                    }

                    if listing.folders.isEmpty && listing.notes.isEmpty {
                        Text(L10n.string("common.empty"))
                            .foregroundStyle(theme.muted)
                            .padding(.leading, 14)
                    }
                }
            } else if let errorMessage {
                ErrorRetryView(message: errorMessage) {
                    Task { await reload() }
                }
                .background(theme.backgroundGradient.ignoresSafeArea())
            } else {
                ProgressView(L10n.string("common.loading"))
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(theme.backgroundGradient.ignoresSafeArea())
            }
        }
        .navigationTitle(titleText)
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                Button {
                    Task { await reload() }
                } label: {
                    Image(systemName: "arrow.clockwise")
                }
                .help(L10n.string("common.reload"))

                Button {
                    nav.requestNewNote(folder: path)
                } label: {
                    Image(systemName: "plus")
                }
                .help(L10n.string("note.new"))
            }
        }
        .onAppear {
            nav.currentFolder = path
        }
        .task(id: "\(path)|\(nav.reloadTick)") {
            await reload()
        }
    }

    private func folderRow(_ folder: FolderEntry) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "folder.fill")
                .foregroundStyle(theme.rose)
                .frame(width: 20)
            VStack(alignment: .leading, spacing: 2) {
                Text(folder.path.split(separator: "/").last.map(String.init) ?? folder.path)
                    .foregroundStyle(theme.ink)
                Text(L10n.format("folder.notes_count", folder.notesTotal))
                    .font(.caption)
                    .foregroundStyle(theme.muted)
            }
        }
    }

    private func noteRow(_ note: NoteSummary) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "doc.text.fill")
                .foregroundStyle(theme.blush)
                .frame(width: 20)
            VStack(alignment: .leading, spacing: 3) {
                Text(note.title)
                    .foregroundStyle(theme.ink)
                    .lineLimit(1)
                let subtitle = noteSubtitle(note)
                if !subtitle.isEmpty {
                    Text(subtitle)
                        .font(.caption)
                        .foregroundStyle(theme.muted)
                        .lineLimit(1)
                }
            }
        }
    }

    private func noteSubtitle(_ note: NoteSummary) -> String {
        let rel = BlossomFormatters.relativeTime(fromMs: note.updatedAt)
        let tags = note.tags.map { "#\($0)" }.joined(separator: " ")
        return [rel, tags].filter { !$0.isEmpty }.joined(separator: "  ·  ")
    }

    private func reload() async {
        guard !isLoading else { return }
        isLoading = true
        defer { isLoading = false }
        do {
            listing = try await container.api.folder(path: path)
            errorMessage = nil
        } catch {
            errorMessage = error.localizedDescription
        }
    }
}
