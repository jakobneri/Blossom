import SwiftUI

struct FolderView: View {
    let path: String
    @Binding var toastMessage: String?

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme

    @State private var listing: FolderListing?
    @State private var isLoading = false
    @State private var errorMessage: String?
    @State private var showNewNote = false

    private var titleText: String {
        if path.isEmpty { return L10n.string("folder.root") }
        return path.split(separator: "/").last.map(String.init) ?? path
    }

    var body: some View {
        Group {
            if let listing {
                List {
                    if !path.isEmpty {
                        Section {
                            Text(path)
                                .font(.caption)
                                .foregroundStyle(theme.muted)
                        }
                        .listRowBackground(Color.clear)
                    }

                    if !listing.folders.isEmpty {
                        Section {
                            ForEach(listing.folders) { folder in
                                NavigationLink(value: BlossomRoute.folder(folder.path)) {
                                    HStack(spacing: 12) {
                                        Image(systemName: "folder.fill")
                                            .foregroundStyle(theme.rose)
                                        VStack(alignment: .leading, spacing: 2) {
                                            Text(folder.path.split(separator: "/").last.map(String.init) ?? folder.path)
                                                .foregroundStyle(theme.ink)
                                            Text(L10n.format("folder.notes_count", folder.notesTotal))
                                                .font(.caption)
                                                .foregroundStyle(theme.muted)
                                        }
                                    }
                                    .padding(.vertical, 2)
                                }
                            }
                        }
                        .listRowBackground(theme.slate.opacity(0.6))
                    }

                    if !listing.notes.isEmpty {
                        Section {
                            ForEach(listing.notes) { note in
                                NavigationLink(value: BlossomRoute.note(note.id)) {
                                    HStack(spacing: 12) {
                                        Image(systemName: "doc.text.fill")
                                            .foregroundStyle(theme.blush)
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
                                    .padding(.vertical, 2)
                                }
                            }
                        }
                        .listRowBackground(theme.slate.opacity(0.6))
                    }

                    if listing.folders.isEmpty && listing.notes.isEmpty {
                        Text(L10n.string("common.empty"))
                            .foregroundStyle(theme.muted)
                            .listRowBackground(Color.clear)
                    }
                }
                .listStyle(.insetGrouped)
                .blossomListSurface(theme)
                .refreshable {
                    await reload()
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
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button {
                    showNewNote = true
                } label: {
                    Image(systemName: "plus")
                }
            }
        }
        .sheet(isPresented: $showNewNote) {
            NavigationStack {
                NoteEditorView(
                    mode: .new(defaultFolder: path),
                    toastMessage: $toastMessage,
                    onSaved: { _ in
                        Task { await reload() }
                    }
                )
            }
        }
        .task(id: path) {
            await reload()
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
