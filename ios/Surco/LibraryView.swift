import SwiftUI
import UIKit

/// Biblioteca: las playlists (propias, importadas, favoritas) y, abajo, importar por link.
struct LibraryView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.palette) private var p
    @State private var link = ""
    @State private var tab = 0
    @State private var path = NavigationPath()
    @State private var naming = false
    @State private var newName = ""
    @State private var removing: PlaylistSummary?
    /// Ordenando las playlists (arrastrándolas, como la cola).
    @State private var ordering = false

    var body: some View {
        NavigationStack(path: $path) {
            ZStack {
                Backdrop().ignoresSafeArea()
                if ordering {
                    orderList
                } else {
                    ScrollView {
                        LazyVStack(alignment: .leading, spacing: 10) {
                            tabs
                            list
                            // Importar va abajo de las playlists: lo de
                            // todos los días queda arriba.
                            importCard.padding(.top, 10)
                        }
                        .padding(.bottom, 16)
                    }
                    .scrollDismissesKeyboard(.immediately)
                    .miniPlayerRoom()
                }
            }
            .navigationTitle(tr("nav_library"))
            .toolbar {
                if ordering {
                    Button(tr("sort_done")) { ordering = false }
                } else if tab == 0, model.ordered.count > 1 {
                    Button { ordering = true } label: {
                        Label(tr("sort"), systemImage: "arrow.up.arrow.down")
                    }
                    .accessibilityLabel(tr("sort"))
                }
            }
            .navigationDestination(for: String.self) { PlaylistView(id: $0) }
            .onChange(of: model.openRequest, initial: true) { _, id in
                guard let id else { return }
                model.openRequest = nil
                path = NavigationPath([id])
            }
            .alert(tr("new_playlist"), isPresented: $naming) {
                TextField(tr("playlist_name"), text: $newName)
                Button(tr("cancel"), role: .cancel) {}
                Button(tr("create")) {
                    let name = newName.trimmingCharacters(in: .whitespaces)
                    if !name.isEmpty, let created = model.createPlaylist(name) { path.append(created.id) }
                    newName = ""
                }
            }
            .confirmationDialog(
                removing.map { trf("remove_playlist_confirm", $0.name) } ?? "",
                isPresented: Binding(get: { removing != nil }, set: { if !$0 { removing = nil } }),
                titleVisibility: .visible
            ) {
                Button(tr("remove"), role: .destructive) {
                    if let r = removing { model.delete(r.id) }
                    removing = nil
                }
            }
        }
        .task {
            // Capturas del CI: ordenar playlists.
            if model.env["SURCO_ORDER"] == "1" { ordering = true }
            if let l = model.env["SURCO_IMPORT"], model.imported.isEmpty {
                link = l
                await importLink(open: model.env["SURCO_SCREEN"] == "playlist")
                tab = 1
            } else if model.env["SURCO_SCREEN"] == "playlist", let first = model.imported.first {
                path.append(first.id)
            }
        }
    }

    private var importCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(tr("import_title")).font(.headline).foregroundStyle(p.text)
            Text(tr("import_subtitle")).font(.subheadline).foregroundStyle(p.secondary)
            HStack(spacing: 8) {
                TextField(tr("import_hint"), text: $link)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .submitLabel(.go)
                    .onSubmit { Task { await importLink(open: true) } }
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .surface(p.raised, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 10))
                Button(tr("paste")) {
                    if let s = UIPasteboard.general.string { link = s }
                }
                .foregroundStyle(p.accent)
            }
            if model.importing {
                ProgressView().frame(maxWidth: .infinity).padding(.vertical, 6)
            } else {
                PillButton(title: tr("import_button"), icon: "arrow.down.circle") {
                    Task { await importLink(open: true) }
                }
                .disabled(link.isEmpty)
                .opacity(link.isEmpty ? 0.5 : 1)
            }
        }
        .padding(16)
        .surface(p.card, in: RoundedRectangle(cornerRadius: p.corner, style: .continuous))
        .overlay {
            RoundedRectangle(cornerRadius: p.corner, style: .continuous)
                .stroke(p.border, lineWidth: p.id == "brutal" ? 2 : 0.5)
        }
        .padding(.horizontal, 20)
        .padding(.top, 8)
    }

    private var tabs: some View {
        Picker("", selection: $tab) {
            Text(tr("tab_playlists")).tag(0)
            Text(tr("tab_imported")).tag(1)
            Text(tr("tab_favorites")).tag(2)
        }
        .pickerStyle(.segmented)
        .padding(.horizontal, 20)
        .padding(.top, 8)
    }

    @ViewBuilder
    private var list: some View {
        switch tab {
        case 0:
            Button { naming = true } label: {
                HStack(spacing: 12) {
                    Image(systemName: "plus")
                        .font(.title2)
                        .foregroundStyle(p.accent)
                        .frame(width: 56, height: 56)
                        .surface(p.raised, in: RoundedRectangle(cornerRadius: p.radius == 0 ? 0 : 10))
                    Text(tr("new_playlist")).fontWeight(.medium).foregroundStyle(p.text)
                    Spacer()
                }
            }
            .buttonStyle(.plain)
            .padding(.horizontal, 20)
            if let fav = model.favorites { playlistRow(fav) }
            // Todas (propias e importadas) en el orden guardado, que se
            // cambia arrastrándolas (botón de ordenar arriba).
            ForEach(model.ordered, id: \.id) { playlistRow($0) }
        case 1:
            if model.imported.isEmpty {
                Text(tr("imported_empty")).foregroundStyle(p.secondary).padding(20)
            }
            ForEach(model.imported, id: \.id) { playlistRow($0) }
        default:
            if let fav = model.favorites, fav.trackCount > 0 {
                playlistRow(fav)
            } else {
                Text(tr("favorites_empty")).foregroundStyle(p.secondary).padding(20)
            }
        }
    }

    private func playlistRow(_ playlist: PlaylistSummary) -> some View {
        NavigationLink(value: playlist.id) {
            HStack(spacing: 12) {
                PlaylistCover(playlist: playlist, size: 56)
                VStack(alignment: .leading, spacing: 2) {
                    Text(playlist.id == "favoritos" ? tr("favorites") : playlist.name)
                        .fontWeight(.medium).lineLimit(1).foregroundStyle(p.text)
                    Text(songsCount(Int(playlist.trackCount))).font(.footnote).foregroundStyle(p.secondary)
                }
                Spacer()
                Image(systemName: "chevron.right").font(.footnote).foregroundStyle(p.secondary)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .contextMenu {
            if playlist.id != "favoritos" {
                Button(tr("remove"), systemImage: "trash", role: .destructive) { removing = playlist }
            }
        }
        .padding(.horizontal, 20)
    }

    /// Las playlists con la manija para arrastrarlas, igual que la cola.
    private var orderList: some View {
        List {
            ForEach(model.ordered, id: \.id) { playlist in
                HStack(spacing: 12) {
                    PlaylistCover(playlist: playlist, size: 44)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(playlist.name).fontWeight(.medium).lineLimit(1).foregroundStyle(p.text)
                        Text(songsCount(Int(playlist.trackCount))).font(.footnote).foregroundStyle(p.secondary)
                    }
                }
                .listRowBackground(Color.clear)
            }
            .onMove { model.movePlaylists(from: $0, to: $1) }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .environment(\.editMode, .constant(.active))
        .miniPlayerRoom()
    }

    private func importLink(open: Bool) async {
        let text = link.trimmingCharacters(in: .whitespacesAndNewlines)
        if let playlist = await model.importPlaylist(text) {
            link = ""
            tab = 1
            if open { path.append(playlist.id) }
        }
    }
}
