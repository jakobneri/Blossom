import SwiftUI

struct NoteEditorView: View {
    enum Mode {
        case new(defaultFolder: String, initialBody: String = "")
        case edit(note: Note)
    }

    let mode: Mode
    @Binding var toastMessage: String?
    var onSaved: ((Note) -> Void)?
    var onReloadRequested: (() -> Void)?

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var title: String
    @State private var path: String
    @State private var tagsText: String
    @State private var bodyText: String
    @State private var isSaving = false
    @State private var errorMessage: String?
    @State private var conflictVersion: Int64?

    init(
        mode: Mode,
        toastMessage: Binding<String?>,
        onSaved: ((Note) -> Void)? = nil,
        onReloadRequested: (() -> Void)? = nil
    ) {
        self.mode = mode
        self._toastMessage = toastMessage
        self.onSaved = onSaved
        self.onReloadRequested = onReloadRequested

        switch mode {
        case .new(let defaultFolder, let initialBody):
            _title = State(initialValue: "")
            _path = State(initialValue: defaultFolder)
            _tagsText = State(initialValue: "")
            _bodyText = State(initialValue: initialBody)
        case .edit(let note):
            _title = State(initialValue: note.title)
            _path = State(initialValue: note.path)
            _tagsText = State(initialValue: note.tags.joined(separator: ", "))
            _bodyText = State(initialValue: note.bodyMd)
        }
    }

    private var isNew: Bool {
        if case .new = mode { return true }
        return false
    }

    private var canSave: Bool {
        !isSaving && (!title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ||
            !bodyText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                if let errorMessage {
                    Text(errorMessage)
                        .font(.footnote)
                        .foregroundStyle(theme.danger)
                }

                field(label: L10n.string("note.title")) {
                    TextField(L10n.string("note.title"), text: $title)
                }

                field(label: isNew ? L10n.string("note.folder_hint") : L10n.string("note.path")) {
                    TextField(isNew ? L10n.string("note.folder_hint") : L10n.string("note.path"), text: $path)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }

                field(label: L10n.string("note.tags")) {
                    TextField(L10n.string("note.tags"), text: $tagsText)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                }

                VStack(alignment: .leading, spacing: 6) {
                    Text(L10n.string("note.markdown"))
                        .font(.caption.weight(.medium))
                        .foregroundStyle(theme.muted)

                    TextEditor(text: $bodyText)
                        .scrollContentBackground(.hidden)
                        .font(.system(.body, design: .monospaced))
                        .foregroundStyle(theme.ink)
                        .frame(minHeight: 280)
                        .padding(10)
                        .background(theme.slate, in: RoundedRectangle(cornerRadius: 10))
                        .overlay(RoundedRectangle(cornerRadius: 10).stroke(theme.line, lineWidth: 1))
                }
            }
            .padding(16)
        }
        .background(theme.backgroundGradient.ignoresSafeArea())
        .navigationTitle(isNew ? L10n.string("note.new") : L10n.string("note.edit"))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button(L10n.string("common.cancel")) {
                    dismiss()
                }
            }
            ToolbarItem(placement: .confirmationAction) {
                if isSaving {
                    ProgressView()
                } else {
                    Button(L10n.string("common.save")) {
                        save(expectedVersion: currentInitialVersion)
                    }
                    .disabled(!canSave)
                }
            }
        }
        .alert(L10n.string("note.conflict.title"), isPresented: Binding(
            get: { conflictVersion != nil },
            set: { if !$0 { conflictVersion = nil } }
        )) {
            Button(L10n.string("note.conflict.save_mine")) {
                if let version = conflictVersion {
                    conflictVersion = nil
                    save(expectedVersion: version)
                }
            }
            Button(L10n.string("common.reload"), role: .cancel) {
                conflictVersion = nil
                onReloadRequested?()
                dismiss()
            }
        } message: {
            Text(L10n.string("note.conflict.message"))
        }
    }

    private var currentInitialVersion: Int64? {
        if case .edit(let note) = mode { return note.version }
        return nil
    }

    @ViewBuilder
    private func field<Content: View>(label: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(label)
                .font(.caption.weight(.medium))
                .foregroundStyle(theme.muted)
            content()
                .padding(10)
                .background(theme.slate, in: RoundedRectangle(cornerRadius: 10))
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(theme.line, lineWidth: 1))
                .foregroundStyle(theme.ink)
        }
    }

    private func save(expectedVersion: Int64?) {
        isSaving = true
        errorMessage = nil

        let trimmedTitle = title.trimmingCharacters(in: .whitespacesAndNewlines)
        let resolvedTitle = trimmedTitle.isEmpty ? BlossomFormatters.titleFromBody(bodyText) : trimmedTitle
        let parsedTags = BlossomFormatters.parseTags(tagsText)

        Task {
            defer { isSaving = false }
            switch mode {
            case .new:
                let folder = path.trimmingCharacters(in: CharacterSet(charactersIn: "/ \n\t"))
                let resolvedPath: String? = folder.isEmpty ? nil : "\(folder)/"
                do {
                    let created = try await container.api.createNote(
                        NewNote(title: resolvedTitle, bodyMd: bodyText, path: resolvedPath, tags: parsedTags)
                    )
                    toastMessage = L10n.string("note.toast.created")
                    onSaved?(created)
                    dismiss()
                } catch BlossomError.network {
                    _ = container.outbox.add(title: resolvedTitle, body: bodyText, folder: folder, tags: parsedTags)
                    toastMessage = L10n.string("note.toast.queued")
                    dismiss()
                } catch {
                    errorMessage = error.localizedDescription
                }

            case .edit(let note):
                let trimmedPath = path.trimmingCharacters(in: .whitespacesAndNewlines)
                do {
                    let updated = try await container.api.updateNote(
                        id: note.id,
                        patch: NotePatch(
                            title: resolvedTitle,
                            bodyMd: bodyText,
                            path: trimmedPath,
                            tags: parsedTags,
                            version: expectedVersion ?? note.version
                        )
                    )
                    toastMessage = L10n.string("note.toast.saved")
                    onSaved?(updated)
                    dismiss()
                } catch let error as BlossomError where error.isConflict {
                    conflictVersion = error.conflictVersion ?? note.version
                } catch {
                    errorMessage = error.localizedDescription
                }
            }
        }
    }
}

struct QuickCaptureSheet: View {
    @Binding var toastMessage: String?

    @Environment(AppContainer.self) private var container
    @Environment(BlossomTheme.self) private var theme
    @Environment(\.dismiss) private var dismiss

    @State private var title = ""
    @State private var bodyText = ""
    @State private var tagsText = ""
    @FocusState private var focusBody: Bool

    private var canSave: Bool {
        !title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ||
            !bodyText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 12) {
                Text(L10n.string("capture.subtitle"))
                    .font(.caption)
                    .foregroundStyle(theme.muted)

                TextField(L10n.string("note.title_optional"), text: $title)
                    .padding(10)
                    .background(theme.slate, in: RoundedRectangle(cornerRadius: 10))
                    .foregroundStyle(theme.ink)

                TextEditor(text: $bodyText)
                    .focused($focusBody)
                    .scrollContentBackground(.hidden)
                    .foregroundStyle(theme.ink)
                    .frame(minHeight: 160)
                    .padding(10)
                    .background(theme.slate, in: RoundedRectangle(cornerRadius: 10))

                TextField(L10n.string("note.tags"), text: $tagsText)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .padding(10)
                    .background(theme.slate, in: RoundedRectangle(cornerRadius: 10))
                    .foregroundStyle(theme.ink)

                Spacer()
            }
            .padding(16)
            .background(theme.backgroundGradient.ignoresSafeArea())
            .navigationTitle(L10n.string("capture.title"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(L10n.string("common.cancel")) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(L10n.string("common.save")) {
                        let t = title.trimmingCharacters(in: .whitespacesAndNewlines)
                        let resolved = t.isEmpty ? BlossomFormatters.titleFromBody(bodyText) : t
                        _ = container.outbox.add(
                            title: resolved,
                            body: bodyText,
                            folder: nil,
                            tags: BlossomFormatters.parseTags(tagsText)
                        )
                        toastMessage = L10n.string("note.toast.queued")
                        dismiss()
                    }
                    .disabled(!canSave)
                }
            }
            .onAppear { focusBody = true }
        }
    }
}
