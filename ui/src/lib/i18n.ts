import { useUiContentPreferencesQuery } from '@/hooks/useMusicQueries';
import type { AppLanguage } from '@/lib/tauri';

const DICTIONARY = {
  id: {
    // Common
    commonRefresh: 'Muat Ulang',
    commonRetry: 'Coba Lagi',
    commonTryAgain: 'Coba Lagi',
    commonReset: 'Reset',
    commonSave: 'Simpan',
    commonCancel: 'Batal',
    commonRemove: 'Hapus',
    commonClose: 'Tutup',
    commonBack: 'Kembali',
    commonPlay: 'Putar',
    commonPause: 'Jeda',
    commonClear: 'Bersihkan',
    commonMore: 'SELENGKAPNYA',
    commonBrowse: 'Jelajah',
    commonSong: 'Lagu',
    commonSongs: 'Lagu',
    commonArtist: 'Artis',
    commonArtists: 'Artis',
    commonAlbum: 'Album',
    commonAlbums: 'Album',
    commonPlaylist: 'Playlist',
    commonPlaylists: 'Playlist',
    commonTime: 'Durasi',
    commonOff: 'Mati',
    commonCenter: 'Tengah',
    commonCustom: 'Kustom',
    commonDefault: 'Default',
    commonAll: 'Semua',
    commonLocal: 'Lokal',
    commonLoading: 'Memuat...',
    commonCheckConnection: 'Periksa koneksi internet kamu lalu coba lagi.',
    commonNothingHere: 'Belum ada konten di sini.',

    // TitleBar
    titleMinimize: 'Kecilkan',
    titleMaximize: 'Perbesar',
    titleRestore: 'Pulihkan',
    titleClose: 'Tutup',
    titleMinimizeToTray: 'Sembunyikan ke System Tray',

    // TopSearchBar
    searchPlaceholder: 'Artis, Lagu, Lirik, dan Lainnya',
    searchAria: 'Cari',
    searchClear: 'Hapus pencarian',

    // Navigation (Sidebar)
    navSearch: 'Cari',
    navHome: 'Beranda',
    navNew: 'Baru',
    navLibrary: 'Koleksi',
    navRecentlyPlayed: 'Baru Diputar',
    navArtists: 'Artis',
    navAlbums: 'Album',
    navSongs: 'Lagu',
    navMadeForYou: 'Dibuat Untukmu',
    navLocalMusic: 'Musik Lokal',
    navPlaylists: 'Playlist',
    navAllPlaylists: 'Semua Playlist',
    navSpotifyPlaylists: 'Playlist Spotify',
    navLikedMusic: 'Musik Disukai',
    navFavoriteSongs: 'Lagu Favorit',
    navAddons: 'Add-on',
    navSettings: 'Pengaturan',
    navCloseSettings: 'Tutup Pengaturan',
    navSignInYtm: 'Masuk dengan YouTube Music',
    navSwitchAccount: 'Ganti Akun',
    navSwitchAccountLower: 'Ganti akun',
    navAddAnotherAccount: 'Tambah akun lain',
    navConnectedServices: 'Layanan Terhubung',
    navConnectSpotify: 'Hubungkan Spotify',
    navImportPlaylists: 'Impor playlist',
    navSpotifyConnected: 'Spotify Terhubung',
    navDisconnectSpotify: 'Putuskan Spotify',
    navActiveAddonsTitle: '{count} add-on aktif',

    // Home
    homeTitle: 'Beranda',
    homeRefresh: 'Muat Ulang',
    homeUnableToLoad: 'Gagal memuat Beranda',
    homeEmptyTitle: 'Beranda kamu masih kosong',
    homeEmptyDesc:
      'Cari lagu, artis, atau album di bilah atas — BitChord otomatis mencari sumber lossless atau memutar langsung dari YouTube Music.',
    homeExploreMusic: 'Jelajahi Musik',
    homeYearInMusic: 'Kilas Balik Musikmu',
    homeMinutesListened: '{minutes} menit didengarkan',
    homeStatsReady: 'Statistik mendengarkan siap',
    homePlaysCount: '{count} putaran',
    homeTopArtist: 'Artis teratas: {artist}',
    homeViewReplay: 'Lihat Replay',

    // New / Explore
    newTitle: 'Baru',
    newUnableToLoad: 'Gagal memuat Baru & Jelajah',
    newEmptyTitle: 'Belum ada rilisan baru',
    newEmptyDesc: 'Coba muat ulang untuk mengambil daftar terbaru dari YouTube Music.',

    // Search
    searchFilterAria: 'Filter hasil pencarian',
    searchBrowseCategories: 'Jelajahi Kategori',
    searchFailed: 'Pencarian gagal',
    searchUnableToReach: 'Tidak dapat terhubung ke YouTube Music.',
    searchNoResults: 'Tidak Ada Hasil',
    searchNoResultsDesc: 'Coba kata kunci lain selain "{query}".',

    // Library
    libraryDiscoverMusic: 'Temukan Musik',
    libraryNoHistoryTitle: 'Belum ada riwayat putar',
    libraryNoHistoryDesc: 'Lagu yang kamu putar di BitChord akan langsung muncul di sini.',
    libraryNoLikedTitle: 'Belum ada Musik Disukai',
    libraryNoLikedDesc: 'Lagu yang kamu sukai di YouTube Music akan muncul otomatis di sini.',
    libraryNoFavoritesTitle: 'Belum ada Lagu Favorit',
    libraryNoFavoritesDesc:
      'Masuk dengan YouTube Music atau tekan ikon hati di bilah pemutar untuk menyimpan lagu favorit.',
    libraryScanning: 'Memindai...',
    libraryRescan: 'Pindai Ulang',
    libraryManageSources: 'Kelola Sumber',
    libraryNoLocalSourcesTitle: 'Belum ada sumber musik lokal atau jaringan',
    libraryNoLocalSourcesDesc:
      'Tambahkan folder musik Windows, jaringan SMB (\\\\server\\share), atau server WebDAV di Pengaturan untuk memindai file FLAC, WAV, ALAC, MP3, M4A, Opus, dan OGG.',
    libraryNoLocalMatchesTitle: 'Tidak ada file audio yang cocok',
    libraryNoLocalMatchesDesc:
      'Jalankan pemindaian koleksi atau periksa filter sumber dan filter audio non-musik 30 detik di Pengaturan.',
    libraryScanLibrary: 'Pindai Koleksi',
    libraryOpenSettings: 'Buka Pengaturan',
    libraryNoArtistsTitle: 'Belum ada Artis',
    libraryNoArtistsDesc: 'Masuk dengan YouTube Music atau putar lagu untuk melihat daftar artis.',
    libraryNoAlbumsTitle: 'Belum ada Album',
    libraryNoAlbumsDesc: 'Masuk dengan YouTube Music atau simpan album untuk melihat koleksimu di sini.',
    libraryPersonalizedMixesTitle: 'Mix pilihan untukmu',
    libraryPersonalizedMixesDesc:
      'Jelajahi dan putar lagu dari Beranda atau Baru untuk membentuk daftar Dibuat Untukmu.',
    librarySongCount: '{count} lagu',
    spotifyPlaylistsTitle: 'Playlist Spotify',
    spotifyPlaylistsSubtitle:
      'Impor dan sinkronkan playlist Spotify ke koleksi lokal untuk diputar lewat add-on FLAC lossless atau YouTube Music.',
    spotifySyncBtn: 'Sinkronkan',
    spotifyResyncBtn: 'Sinkron Ulang',
    spotifySyncing: 'Menyinkronkan...',
    spotifySyncProgress: 'Mencocokkan {completed}/{total} lagu ({matched} cocok)...',
    spotifySyncComplete:
      'Berhasil menyinkronkan "{title}": {matched} dari {total} lagu cocok dan tersimpan di playlist lokal.',
    spotifySyncedBadge: 'Tersinkron ({count})',
    spotifyOpenSynced: 'Buka',
    spotifyEmptyTitle: 'Tidak ada playlist Spotify',
    spotifyEmptyDesc: 'Buat atau ikuti playlist di Spotify lalu muat ulang daftar ini.',
    spotifySignInPromptTitle: 'Hubungkan akun Spotify',
    spotifySignInPromptDesc:
      'Masuk ke Spotify secara native untuk melihat dan menyinkronkan seluruh playlist serta Liked Songs kamu.',
    spotifyUnableToLoad: 'Gagal memuat playlist Spotify',
    localPlaylistSourceSpotify: 'Spotify',
    localPlaylistSourceLocal: 'Lokal',

    // Album / Artist / Playlist / Browse Detail
    albumUnableToLoad: 'Gagal memuat Album',
    artistUnableToLoad: 'Gagal memuat Artis',
    artistShuffleTopSongs: 'Acak Lagu Teratas',
    artistLatestRelease: 'Rilisan Terbaru',
    artistTopSongs: 'Lagu Teratas',
    artistAbout: 'Tentang {name}',
    playlistLoadingTracks: 'Memuat daftar lagu...',
    playlistUnableToLoad: 'Gagal memuat {title}',
    playlistEmptyTitle: 'Playlist ini kosong',
    playlistEmptyDesc: 'Lagu yang ditambahkan ke playlist YouTube Music ini akan muncul di sini.',
    browseUnableToLoad: 'Gagal memuat {title}',

    // Player & Now Playing
    playerShuffle: 'Acak',
    playerPrevious: 'Sebelumnya',
    playerPlay: 'Putar',
    playerPause: 'Jeda',
    playerLoading: 'Memuat',
    playerNext: 'Berikutnya',
    playerRepeat: 'Ulangi',
    playerRepeatAll: 'Ulangi semua',
    playerRepeatOne: 'Ulangi satu',
    playerLyrics: 'Lirik',
    playerUpNext: 'Berikutnya',
    playerVolume: 'Volume',
    playerMute: 'Bisukan',
    playerUnmute: 'Bunyikan',
    playerPlayNext: 'Putar Berikutnya',
    playerAddToQueue: 'Tambah ke Antrean',
    playerGoToArtist: 'Lihat Artis',
    playerGoToAlbum: 'Lihat Album',
    playerAddLiked: 'Tambah ke Musik Disukai',
    playerRemoveLiked: 'Hapus dari Musik Disukai',
    playerAddToPlaylist: 'Tambah ke Playlist',
    playlistNewPlaylist: 'Playlist Baru',
    playlistNamePlaceholder: 'Nama playlist',
    playlistCreateBtn: 'Buat',
    playlistCreating: 'Membuat...',
    playlistDestYoutube: 'YouTube Music',
    playlistDestLocal: 'Playlist Lokal',
    playlistDestLocalShort: 'Lokal',
    playlistNoneYet: 'Belum ada playlist. Buat baru di atas.',
    playerStatsForNerds: 'Statistik Audio',
    playerOpenFullScreen: 'Buka pemutar layar penuh',
    playerMoreActions: 'Tindakan lainnya',
    playerNothingPlaying: 'Tidak Ada Lagu Diputar',
    playerSelectTrackHint: 'Pilih lagu dari Beranda atau Pencarian',
    playerMinimizeNowPlaying: 'Tutup Layar Penuh',
    playerSeekPosition: 'Posisi pemutaran',
    playerAddonFallbackNotice: 'Sumber lagu dari add-on tidak tersedia — dialihkan ke YouTube Music.',
    playerSwitchAudioQuality: 'Ganti Kualitas Audio',

    // Queue / Right Side Panel
    queuePlayingFrom: 'Memutar dari {source}',
    queueEmptyTitle: 'Antrean masih kosong',
    queueEmptyDesc: 'Lagu yang kamu pilih Putar Berikutnya atau Tambah ke Antrean akan tampil di sini.',
    queueUserQueue: 'Antrean Pengguna',
    queueContinueFrom: 'Lanjutkan dari {source}',
    queueContinuePlaying: 'Lanjutkan Memutar',
    queueAutoplay: 'Putar Otomatis',
    queueAutoplayDesc: 'Musik serupa dari radio YouTube Music.',
    queueClosePanel: 'Tutup panel',

    // Lyrics
    lyricsNoTrackTitle: 'Tidak Ada Lagu Diputar',
    lyricsNoTrackDesc: 'Putar lagu untuk menampilkan lirik karaoke tersinkronisasi.',
    lyricsUnavailableTitle: 'Lirik tidak tersedia',
    lyricsUnavailableDesc: 'Tidak ditemukan lirik yang cocok dari penyedia lirik yang aktif.',
    lyricsVideoUnavailableDesc: 'Lirik tidak tersedia untuk music video.',

    // Stats for Nerds Popover
    statsTitle: 'Pipeline Audio · Statistik Audio',
    statsClose: 'Tutup Statistik Audio',
    statsNoTelemetry:
      'Belum ada telemetri dekoder aktif. Putar lagu untuk memeriksa statistik WASAPI & Symphonia.',
    statsCodec: 'Kodek (Terukur)',
    statsSource: 'Sumber',
    statsSampleRate: 'Laju Sampel',
    statsBitDepth: 'Kedalaman Bit',
    statsBitrate: 'Bitrate',
    statsChannels: 'Kanal',
    statsDspCrossfade: 'DSP Crossfade',
    statsZeroTouch: 'Bypass Bit-Exact',
    statsOutputPipeline: 'Pipeline Output',
    statsNativeLocalStream: 'Stream Lokal / Jaringan Asli',
    statsSelectQuality: 'Pilih Kualitas Audio',
    statsSwitchSeamless: 'Ganti sumber tanpa ulang lagu',
    statsYtmOriginal: 'Opus / AAC · Versi asli',
    statsEnableAddonFirst: 'Aktifkan add-on dulu',
    statsRetryFlac: 'Coba lagi · FLAC',
    statsFlacHiRes: 'FLAC / Hi-Res',
    statsLosslessUnavailable: 'Versi lossless tidak tersedia untuk lagu ini',
    statsLosslessFailed: 'Gagal meningkatkan ke versi lossless',

    // Add-on Manager Modal
    addonManagerTitle: 'Manajer Add-on',
    addonManagerSubtitle:
      'Sumber audio lossless HTTP/JSON eksternal (otomatis kembali ke YouTube Music jika tidak ditemukan)',
    addonManagerClose: 'Tutup Manajer Add-on',
    addonInstallLabel: 'Pasang melalui URL manifest.json',
    addonInstallBtn: 'Pasang',
    addonAlreadyInstalled: 'URL add-on ini sudah terpasang.',
    addonLoading: 'Memuat add-on terpasang...',
    addonEmptyTitle: 'Belum ada add-on terpasang',
    addonEmptyDesc:
      'Tempel URL manifest.json bergaya Stremio di atas untuk mengaktifkan streaming FLAC Hi-Res.',
    addonActiveHealthy: 'Aktif & Sehat',
    addonDisabled: 'Nonaktif',
    addonLosslessVerified: 'Lossless Terverifikasi',
    addonDownloads: 'Unduhan',
    addonAuthRequired: 'Perlu Autentikasi',
    addonMoveUp: 'Naikkan prioritas',
    addonMoveDown: 'Turunkan prioritas',
    addonPreferredQuality: 'Kualitas Stream Pilihan',
    addonConfirmRemove: 'Hapus "{name}" secara permanen?',

    // Replay Modal
    replaySubtitle: 'Sorotan riwayat mendengarkan lokalmu tahun ini',
    replayDecemberSeason: 'Musim Desember',
    replayCalculating: 'Menghitung Replay {year}...',
    replayNoHistoryTitle: 'Belum ada riwayat mendengarkan untuk {year}',
    replayNoHistoryDesc:
      'Setiap lagu yang kamu dengarkan minimal 15 detik otomatis dicatat secara lokal di BitChord sepanjang tahun. Mulai putar musik untuk membangun Replay {year}.',
    replayMinutesListenedHeading: 'Menit Didengarkan',
    replayMinutesInYear: 'menit di {year}',
    replayPlaysRecorded: 'putaran tercatat',
    replayTopArtistsCount: 'artis teratas',
    replayTopArtistBadge: 'Artis #1',
    replayTopArtistsHeading: 'Artis Teratas',
    replayByTimeListened: 'Berdasarkan durasi dengar',
    replayTopSongsHeading: 'Lagu Teratas',
    replayClickToPlay: 'Klik untuk putar',
    replayTopAlbumsHeading: 'Album Teratas',
    replayMinShort: 'mnt',
    replayPlaySingular: 'putaran',
    replayPlayPlural: 'putaran',

    // Settings
    settingsTitle: 'Pengaturan',
    settingsSubtitle:
      'Akun YouTube Music, pipeline audio DSP, tampilan, preferensi konten, bahasa, dan add-on lossless.',
    sectionAccount: 'Akun',
    sectionAudioDsp: 'Pemutaran Audio & DSP',
    sectionContentPrefs: 'Preferensi Konten',
    sectionLyricsSources: 'Sumber Lirik',
    sectionIntegrations: 'Integrasi',
    sectionAppearance: 'Tampilan',
    sectionLocalSources: 'Musik Lokal & Jaringan',
    sectionSourcesRuntime: 'Sumber & Runtime',
    sectionBackupRestore: 'Cadangkan & Pulihkan',

    // Settings: Account
    accountYtmTitle: 'Akun YouTube Music',
    accountSavedCount: '{count} akun tersimpan',
    accountSignedInSummary: 'Masuk ke YouTube Music · {count} akun tersimpan',
    accountAddBtn: 'Tambah akun',
    accountSwitchTitle: 'Ganti Akun',
    accountSignInDesc:
      'Masuk secara native untuk menyinkronkan Musik Disukai, Playlist, Album Koleksi, Artis, dan Beranda personalmu.',
    accountSpotifyTitle: 'Akun Spotify',
    accountSpotifyDesc:
      'Masuk secara native tanpa ekstensi browser untuk menyinkronkan playlist dan Liked Songs Spotify ke koleksi lokal.',
    accountSpotifySignIn: 'Masuk ke Spotify',
    accountSpotifySignOut: 'Keluar',
    accountSpotifyConnected: 'Terhubung ke Spotify',

    // Settings: Audio & DSP
    dspZeroTouchBadge: 'Bypass Bit-Exact Tanpa Sentuhan',
    dspActiveBadge: 'DSP Aktif',
    dspOutputDeviceTitle: 'Perangkat Output',
    dspOutputDeviceDesc:
      'Pilih endpoint output Windows WASAPI secara langsung tanpa perlu memulai ulang aplikasi.',
    dspSystemDefault: 'Default Sistem (Windows)',
    dspDisconnected: 'Terputus',
    dspCrossfadeTitle: 'Crossfade Equal-Power',
    dspCrossfadeDesc:
      'Transisi halus antar lagu dengan daya konstan (0 dtk = bypass gapless bit-exact).',
    dspLoudnessTitle: 'Normalisasi kenyaringan',
    dspLoudnessDesc:
      'Samakan volume lagu secara otomatis menggunakan metadata stream loudnessDb YouTube Music.',
    dspSkipSilenceTitle: 'Lewati jeda hening',
    dspSkipSilenceDesc:
      'Otomatis lewati bagian hening berkepanjangan (< -60 dB lebih dari 1 detik).',
    dspBalanceTitle: 'Keseimbangan Stereo',
    dspBalanceDesc: 'Atur keseimbangan kanal stereo Kiri / Kanan.',
    dspBalanceResetTitle: 'Kembalikan keseimbangan ke Tengah',
    dspEqTitle: 'Equalizer 7-Band',
    dspEqDesc: 'Equalizer biquad IIR 7-band real-time (-12 dB hingga +12 dB) tanpa alokasi memori.',
    dspEqFlat: 'Datar',
    dspEqBassBoost: 'Bass Boost',
    dspEqVocal: 'Vokal',
    dspEqTreble: 'Treble',

    // Settings: Discord RPC
    discordTitle: 'Discord Rich Presence',
    discordDesc:
      'Aktifkan Discord Rich Presence secara native lewat Discord Desktop IPC tanpa ekstensi browser.',
    discordConnected: 'Terhubung ke Discord Desktop',
    discordDisabled: 'Nonaktif',
    discordNotDetected: 'Discord tidak terdeteksi',
    discordLosslessTitle: 'Tampilkan kualitas Hi-Res / Lossless di status',
    discordLosslessDesc:
      'Tampilkan format audio (mis. FLAC 24-bit/96kHz • BitChord) saat kursor diarahkan ke sampul album.',
    discordClearOnPauseTitle: 'Hapus status saat dijeda',
    discordClearOnPauseDesc:
      'Hapus aktivitas mendengarkan segera saat dijeda alih-alih menampilkan status jeda.',
    discordClientIdTitle: 'Application Client ID Kustom',
    discordClientIdDesc:
      'ID Aplikasi Discord Developer opsional. Kosongkan untuk memakai default BitChord ({defaultId}).',

    // Settings: Appearance, Zoom, Language
    themeTitle: 'Tema',
    themeDesc: 'Lapisan frosted glass beradaptasi dengan efek Windows 11 Mica / Acrylic.',
    themeDark: 'Gelap',
    themeLight: 'Terang',
    themeSystem: 'Sistem',
    zoomTitle: 'Tingkat Zoom',
    zoomSubtitle: 'Atur skala antarmuka WebView2 secara presisi tanpa distorsi.',
    zoomShortcutHint: 'Pintasan',
    zoomDense: 'Padat',
    zoomDefault: 'Default',
    zoomSpacious: 'Lega',
    zoomReset: 'Reset',
    languageTitle: 'Bahasa Aplikasi',
    languageDesc: 'Pilih bahasa antarmuka menyeluruh untuk seluruh bagian aplikasi.',
    languageIndonesian: 'Bahasa Indonesia',
    languageEnglish: 'English',

    // Settings: Content Preferences
    prefMusicOnlyTitle: 'Utamakan versi musik resmi (ATV)',
    prefMusicOnlyDesc:
      'Saat aktif, otomatis prioritaskan versi audio resmi (ATV) dibandingkan video musik ketika memutar item dari YouTube Music.',
    prefHideRecentsTitle: 'Sembunyikan Baru Diputar di Beranda',
    prefHideRecentsDesc: 'Sembunyikan rak Baru Diputar / Dengarkan Lagi dari halaman Beranda.',
    prefHideVideosTitle: 'Sembunyikan Video dari Beranda',
    prefHideVideosDesc: 'Sembunyikan rak video musik dan item video dari halaman Beranda.',
    prefHideTopPicksTitle: 'Sembunyikan Pilihan Teratas',
    prefHideTopPicksDesc: 'Sembunyikan rak Pilihan Cepat / Pilihan Teratas dari halaman Beranda.',
    prefHideMoodsTitle: 'Sembunyikan Mood & Genre',
    prefHideMoodsDesc: 'Sembunyikan rak suasana hati dan genre dari halaman Beranda.',
    prefBlurLyricsTitle: 'Buramkan baris lirik tidak aktif',
    prefBlurLyricsDesc:
      'Terapkan efek blur halus pada baris lirik yang belum atau sudah lewat agar fokus tetap pada baris aktif.',

    // Settings: Lyrics Sources
    lyricsSourcesTitle: 'Prioritas Penyedia Lirik',
    lyricsSourcesDesc:
      'Atur urutan prioritas dan aktif/nonaktif ke-11 penyedia lirik untuk parallel race. Perubahan langsung berlaku pada pencarian berikutnya.',
    lyricsSourcesReset: 'Urutan Default',
    lyricsSourcesMoveUp: 'Naikkan prioritas',
    lyricsSourcesMoveDown: 'Turunkan prioritas',
    lyricsSourcesEnabledCount: 'aktif',
    lyricsWordSync: 'Sinkron Kata',
    lyricsLineSync: 'Sinkron Baris',
    lyricsPlainText: 'Teks Polos',

    // Settings: Local Music & Network Sources
    localIndexedTitle: 'Folder Terindeks & Jaringan Bersama',
    localIndexedDesc:
      'Memindai folder Windows lokal, jaringan SMB (\\\\server\\share), dan server WebDAV untuk file FLAC, WAV, ALAC, MP3, M4A, Opus, dan OGG.',
    localEmptyList:
      'Belum ada folder lokal atau jaringan bersama yang diatur. Tambahkan folder atau SMB/WebDAV di bawah.',
    localTrackCount: '{count} lagu',
    localAddFolderTitle: 'Tambah Folder Musik Lokal',
    localAddFolderDesc:
      'Pilih folder Windows atau masukkan path (mis. C:\\Users\\Kamu\\Music) untuk memindai lagu offline.',
    localBrowseBtn: 'Pilih',
    localAddFolderBtn: 'Tambah Folder',
    localFilterNonMusicTitle: 'Filter audio non-musik',
    localFilterNonMusicDesc:
      'Sembunyikan klip audio berdurasi kurang dari 30 detik agar rekaman suara dan efek sistem tidak memenuhi koleksi musik.',
    localNetworkTitle: 'Atur Jaringan Bersama SMB / WebDAV',
    localNetworkDesc:
      'Putar koleksi lossless langsung dari NAS atau server WebDAV cloud melalui Symphonia & WASAPI.',
    localDisplayNamePlaceholder: 'Nama Tampilan (opsional)',
    localUsernamePlaceholder: 'Nama Pengguna (opsional)',
    localPasswordPlaceholder: 'Kata Sandi (opsional)',
    localSaveShareBtn: 'Simpan Jaringan',
    localNoticeAdded: 'Menambahkan "{name}" dan mengindeks {count} lagu{filtered}.',
    localNoticeConfigured: 'Berhasil menyimpan sumber {kind} "{name}".',
    localNoticeScanned: 'Memindai {folders} sumber: {count} lagu terindeks{filtered}.',
    localNoticeFilteredSuffix: ' ({count} klip <30 dtk disembunyikan)',

    // Settings: Sources & Runtime
    runtimeAddonsTitle: 'Add-on Lossless Eksternal',
    runtimeAddonsCount: '{count} add-on manifest HTTP/JSON terpasang',
    runtimeManageAddonsBtn: 'Kelola Add-on',
    runtimeModeTitle: 'Mode Resolusi Lossless Add-on',
    runtimeModeDesc:
      'Pilih kapan add-on lossless dipanggil. Tidak ada auto-upgrade di tengah lagu.',
    runtimeModeBeforePlay: 'Resolve Sebelum Putar',
    runtimeModeBeforePlayDesc:
      'Resolve stream lossless dari add-on terlebih dahulu sebelum playback dimulai.',
    runtimeModeManual: 'Manual / On-Demand',
    runtimeModeManualDesc:
      'Langsung putar YouTube Music tanpa jeda; upgrade manual lewat Statistik Audio.',
    runtimeModeDisabled: 'Hanya YouTube Music',
    runtimeModeDisabledDesc:
      'Nonaktifkan lookup add-on dan selalu putar langsung dari YouTube Music.',
    runtimeCoreEngine: 'Mesin Inti',
    runtimeInnertubeClient: 'Klien InnerTube',

    // Settings: Backup & Restore
    backupReplaySummary: '{minutes} menit didengarkan · {plays} putaran tercatat tahun ini.',
    backupReplayEmpty: 'Lihat progres mendengarkan lokalmu untuk tahun ini kapan saja.',
    backupOpenReplay: 'Buka Replay',
    backupJsonTitle: 'Cadangan Data Lokal (JSON)',
    backupJsonDesc:
      'Ekspor atau pulihkan riwayat pemutaran, playlist lokal, add-on terpasang, dan pengaturan aplikasi dalam satu file JSON.',
    backupExportBtn: 'Ekspor data (JSON)',
    backupImportBtn: 'Impor data (JSON)',
    backupExportedNotice: 'Cadangan berhasil diekspor sebagai {file}.',
    backupImportedNotice:
      'Berhasil memulihkan {history} riwayat, {playlists} playlist, {addons} add-on, dan {settings} pengaturan.',
  },
  en: {
    // Common
    commonRefresh: 'Refresh',
    commonRetry: 'Retry',
    commonTryAgain: 'Try Again',
    commonReset: 'Reset',
    commonSave: 'Save',
    commonCancel: 'Cancel',
    commonRemove: 'Remove',
    commonClose: 'Close',
    commonBack: 'Back',
    commonPlay: 'Play',
    commonPause: 'Pause',
    commonClear: 'Clear',
    commonMore: 'MORE',
    commonBrowse: 'Browse',
    commonSong: 'Song',
    commonSongs: 'Songs',
    commonArtist: 'Artist',
    commonArtists: 'Artists',
    commonAlbum: 'Album',
    commonAlbums: 'Albums',
    commonPlaylist: 'Playlist',
    commonPlaylists: 'Playlists',
    commonTime: 'Time',
    commonOff: 'Off',
    commonCenter: 'Center',
    commonCustom: 'Custom',
    commonDefault: 'Default',
    commonAll: 'All',
    commonLocal: 'Local',
    commonLoading: 'Loading...',
    commonCheckConnection: 'Check your internet connection and try again.',
    commonNothingHere: 'Nothing here yet.',

    // TitleBar
    titleMinimize: 'Minimize',
    titleMaximize: 'Maximize',
    titleRestore: 'Restore',
    titleClose: 'Close',
    titleMinimizeToTray: 'Minimize to System Tray',

    // TopSearchBar
    searchPlaceholder: 'Artists, Songs, Lyrics, and More',
    searchAria: 'Search',
    searchClear: 'Clear search',

    // Navigation (Sidebar)
    navSearch: 'Search',
    navHome: 'Home',
    navNew: 'New',
    navLibrary: 'Library',
    navRecentlyPlayed: 'Recently Played',
    navArtists: 'Artists',
    navAlbums: 'Albums',
    navSongs: 'Songs',
    navMadeForYou: 'Made for You',
    navLocalMusic: 'Local Music',
    navPlaylists: 'Playlists',
    navAllPlaylists: 'All Playlists',
    navSpotifyPlaylists: 'Spotify Playlists',
    navLikedMusic: 'Liked Music',
    navFavoriteSongs: 'Favorite Songs',
    navAddons: 'Add-ons',
    navSettings: 'Settings',
    navCloseSettings: 'Close Settings',
    navSignInYtm: 'Sign in with YouTube Music',
    navSwitchAccount: 'Switch Account',
    navSwitchAccountLower: 'Switch account',
    navAddAnotherAccount: 'Add another account',
    navConnectedServices: 'Connected Services',
    navConnectSpotify: 'Connect Spotify',
    navImportPlaylists: 'Import playlists',
    navSpotifyConnected: 'Spotify Connected',
    navDisconnectSpotify: 'Disconnect Spotify',
    navActiveAddonsTitle: '{count} active add-on(s)',

    // Home
    homeTitle: 'Home',
    homeRefresh: 'Refresh',
    homeUnableToLoad: 'Unable to load Home Feed',
    homeEmptyTitle: 'Your Home Feed is empty',
    homeEmptyDesc:
      'Search for any song, artist, or album in the top bar — BitChord automatically resolves lossless add-ons or falls back seamlessly to YouTube Music.',
    homeExploreMusic: 'Explore Music',
    homeYearInMusic: 'Your Year in Music',
    homeMinutesListened: '{minutes} minutes listened',
    homeStatsReady: 'Listening stats ready',
    homePlaysCount: '{count} plays',
    homeTopArtist: 'Top artist: {artist}',
    homeViewReplay: 'View Replay',

    // New / Explore
    newTitle: 'New',
    newUnableToLoad: 'Unable to load New & Explore',
    newEmptyTitle: 'No new releases available',
    newEmptyDesc: 'Try refreshing to fetch the latest YouTube Music Explore shelves.',

    // Search
    searchFilterAria: 'Filter search results',
    searchBrowseCategories: 'Browse Categories',
    searchFailed: 'Search failed',
    searchUnableToReach: 'Unable to reach YouTube Music.',
    searchNoResults: 'No Results',
    searchNoResultsDesc: 'Try a new search for something other than "{query}".',

    // Library
    libraryDiscoverMusic: 'Discover Music',
    libraryNoHistoryTitle: 'No listening history yet',
    libraryNoHistoryDesc: 'Songs you play in BitChord appear here immediately for quick replay.',
    libraryNoLikedTitle: 'No Liked Music yet',
    libraryNoLikedDesc: 'Songs you like on YouTube Music will appear here automatically.',
    libraryNoFavoritesTitle: 'No Favorite Songs yet',
    libraryNoFavoritesDesc:
      'Sign in with YouTube Music or tap the heart icon in the player bar to save your favorite tracks.',
    libraryScanning: 'Scanning...',
    libraryRescan: 'Rescan',
    libraryManageSources: 'Manage Sources',
    libraryNoLocalSourcesTitle: 'No local or network music sources yet',
    libraryNoLocalSourcesDesc:
      'Add Windows music folders, SMB shares (\\\\server\\share), or WebDAV servers in Settings to index and play FLAC, WAV, ALAC, MP3, M4A, Opus, and OGG files.',
    libraryNoLocalMatchesTitle: 'No matching audio tracks found',
    libraryNoLocalMatchesDesc:
      'Run a library scan or check your source filter / 30-second non-music filter in Settings.',
    libraryScanLibrary: 'Scan Library',
    libraryOpenSettings: 'Open Settings',
    libraryNoArtistsTitle: 'No Artists yet',
    libraryNoArtistsDesc:
      'Sign in with YouTube Music or play songs to see your library artists here.',
    libraryNoAlbumsTitle: 'No Albums yet',
    libraryNoAlbumsDesc:
      'Sign in with YouTube Music or save albums to see your collection here.',
    libraryPersonalizedMixesTitle: 'Personalized mixes',
    libraryPersonalizedMixesDesc:
      'Explore and play songs from Home or New to build your Made for You mixes.',
    librarySongCount: '{count} songs',
    spotifyPlaylistsTitle: 'Spotify Playlists',
    spotifyPlaylistsSubtitle:
      'Import and sync your Spotify playlists into local playlists — playback automatically routes through lossless FLAC add-ons or YouTube Music.',
    spotifySyncBtn: 'Sync / Import',
    spotifyResyncBtn: 'Re-sync',
    spotifySyncing: 'Syncing...',
    spotifySyncProgress: 'Matching {completed}/{total} tracks ({matched} matched)...',
    spotifySyncComplete:
      'Synced "{title}": {matched} of {total} tracks matched and saved to local playlists.',
    spotifySyncedBadge: 'Synced ({count})',
    spotifyOpenSynced: 'Open',
    spotifyEmptyTitle: 'No Spotify playlists found',
    spotifyEmptyDesc: 'Create or follow playlists on Spotify and refresh this list.',
    spotifySignInPromptTitle: 'Connect your Spotify account',
    spotifySignInPromptDesc:
      'Sign in natively to browse and sync all your Spotify playlists and Liked Songs.',
    spotifyUnableToLoad: 'Unable to load Spotify playlists',
    localPlaylistSourceSpotify: 'Spotify',
    localPlaylistSourceLocal: 'Local',

    // Album / Artist / Playlist / Browse Detail
    albumUnableToLoad: 'Unable to load Album',
    artistUnableToLoad: 'Unable to load Artist',
    artistShuffleTopSongs: 'Shuffle Top Songs',
    artistLatestRelease: 'Latest Release',
    artistTopSongs: 'Top Songs',
    artistAbout: 'About {name}',
    playlistLoadingTracks: 'Loading tracks...',
    playlistUnableToLoad: 'Unable to load {title}',
    playlistEmptyTitle: 'This playlist is empty',
    playlistEmptyDesc: 'Songs added to this YouTube Music playlist will appear here.',
    browseUnableToLoad: 'Unable to load {title}',

    // Player & Now Playing
    playerShuffle: 'Shuffle',
    playerPrevious: 'Previous',
    playerPlay: 'Play',
    playerPause: 'Pause',
    playerLoading: 'Loading',
    playerNext: 'Next',
    playerRepeat: 'Repeat',
    playerRepeatAll: 'Repeat all',
    playerRepeatOne: 'Repeat one',
    playerLyrics: 'Lyrics',
    playerUpNext: 'Up Next',
    playerVolume: 'Volume',
    playerMute: 'Mute',
    playerUnmute: 'Unmute',
    playerPlayNext: 'Play Next',
    playerAddToQueue: 'Add to Queue',
    playerGoToArtist: 'Go to Artist',
    playerGoToAlbum: 'Go to Album',
    playerAddLiked: 'Add to Liked Music',
    playerRemoveLiked: 'Remove from Liked Music',
    playerAddToPlaylist: 'Add to Playlist',
    playlistNewPlaylist: 'New Playlist',
    playlistNamePlaceholder: 'Playlist name',
    playlistCreateBtn: 'Create',
    playlistCreating: 'Creating...',
    playlistDestYoutube: 'YouTube Music',
    playlistDestLocal: 'Local Playlist',
    playlistDestLocalShort: 'Local',
    playlistNoneYet: 'No playlists yet. Create one above.',
    playerStatsForNerds: 'Stats for Nerds',
    playerOpenFullScreen: 'Open full screen player',
    playerMoreActions: 'More track actions',
    playerNothingPlaying: 'Nothing Playing',
    playerSelectTrackHint: 'Select a track from Home or Search',
    playerMinimizeNowPlaying: 'Minimize Now Playing',
    playerSeekPosition: 'Seek position',
    playerAddonFallbackNotice: 'Add-on audio source unavailable — switched to YouTube Music.',
    playerSwitchAudioQuality: 'Switch Audio Quality',

    // Queue / Right Side Panel
    queuePlayingFrom: 'Playing from {source}',
    queueEmptyTitle: 'Nothing in Up Next',
    queueEmptyDesc: 'Songs you play next or add to queue appear here.',
    queueUserQueue: 'User Queue',
    queueContinueFrom: 'Continue from {source}',
    queueContinuePlaying: 'Continue Playing',
    queueAutoplay: 'AutoPlay',
    queueAutoplayDesc: "Similar music, from YouTube Music's radio.",
    queueClosePanel: 'Close panel',

    // Lyrics
    lyricsNoTrackTitle: 'No Track Playing',
    lyricsNoTrackDesc: 'Play a song to view karaoke word-synced lyrics.',
    lyricsUnavailableTitle: 'Lyrics not available',
    lyricsUnavailableDesc: 'No matching lyrics found across enabled lyric providers for this track.',
    lyricsVideoUnavailableDesc: 'Synced lyrics are not available for music videos.',

    // Stats for Nerds Popover
    statsTitle: 'Audio Pipeline · Stats for Nerds',
    statsClose: 'Close Stats for Nerds',
    statsNoTelemetry:
      'No active decoder telemetry yet. Play a track to inspect measured WASAPI & Symphonia stats.',
    statsCodec: 'Codec (Measured)',
    statsSource: 'Source',
    statsSampleRate: 'Sample Rate',
    statsBitDepth: 'Bit Depth',
    statsBitrate: 'Bitrate',
    statsChannels: 'Channels',
    statsDspCrossfade: 'DSP Crossfade',
    statsZeroTouch: 'Zero-Touch Bypass',
    statsOutputPipeline: 'Output Pipeline',
    statsNativeLocalStream: 'Native Local / Network Stream',
    statsSelectQuality: 'Select Audio Quality',
    statsSwitchSeamless: 'Switch source without restarting track',
    statsYtmOriginal: 'Opus / AAC · Original stream',
    statsEnableAddonFirst: 'Enable an add-on first',
    statsRetryFlac: 'Try again · FLAC',
    statsFlacHiRes: 'FLAC / Hi-Res',
    statsLosslessUnavailable: 'Lossless version is not available for this track',
    statsLosslessFailed: 'Failed to upgrade to lossless stream',

    // Add-on Manager Modal
    addonManagerTitle: 'Add-on Manager',
    addonManagerSubtitle:
      'Remote HTTP/JSON lossless audio sources (falls back to YouTube Music automatically)',
    addonManagerClose: 'Close Add-on Manager',
    addonInstallLabel: 'Install via manifest.json URL',
    addonInstallBtn: 'Install',
    addonAlreadyInstalled: 'This add-on URL is already installed.',
    addonLoading: 'Loading installed add-ons...',
    addonEmptyTitle: 'No add-ons installed',
    addonEmptyDesc:
      'Paste a Stremio-style BitChord manifest.json URL above to unlock Hi-Res FLAC streaming.',
    addonActiveHealthy: 'Active & Healthy',
    addonDisabled: 'Disabled',
    addonLosslessVerified: 'Lossless Verified',
    addonDownloads: 'Downloads',
    addonAuthRequired: 'Auth Required',
    addonMoveUp: 'Move up priority',
    addonMoveDown: 'Move down priority',
    addonPreferredQuality: 'Preferred Stream Quality',
    addonConfirmRemove: 'Remove "{name}" permanently?',

    // Replay Modal
    replaySubtitle: 'Your local listening highlights from this year',
    replayDecemberSeason: 'December Season',
    replayCalculating: 'Calculating your Replay {year}...',
    replayNoHistoryTitle: 'No listening history for {year} yet',
    replayNoHistoryDesc:
      'Every song you listen to for at least 15 seconds is automatically recorded locally in BitChord throughout the year. Start playing music to build your Replay {year}.',
    replayMinutesListenedHeading: 'Minutes Listened',
    replayMinutesInYear: 'minutes in {year}',
    replayPlaysRecorded: 'plays recorded',
    replayTopArtistsCount: 'top artists',
    replayTopArtistBadge: '#1 Artist',
    replayTopArtistsHeading: 'Top Artists',
    replayByTimeListened: 'By time listened',
    replayTopSongsHeading: 'Top Songs',
    replayClickToPlay: 'Click to play',
    replayTopAlbumsHeading: 'Top Albums',
    replayMinShort: 'min',
    replayPlaySingular: 'play',
    replayPlayPlural: 'plays',

    // Settings
    settingsTitle: 'Settings',
    settingsSubtitle:
      'YouTube Music account, audio DSP pipeline, appearance, content preferences, language, and external lossless add-ons.',
    sectionAccount: 'Account',
    sectionAudioDsp: 'Audio Playback & DSP',
    sectionContentPrefs: 'Content Preferences',
    sectionLyricsSources: 'Lyrics Sources',
    sectionIntegrations: 'Integrations',
    sectionAppearance: 'Appearance',
    sectionLocalSources: 'Local Music & Network Sources',
    sectionSourcesRuntime: 'Sources & Runtime',
    sectionBackupRestore: 'Backup and Restore',

    // Settings: Account
    accountYtmTitle: 'YouTube Music Account',
    accountSavedCount: '{count} saved accounts',
    accountSignedInSummary: 'Signed in to YouTube Music · {count} saved accounts',
    accountAddBtn: 'Add account',
    accountSwitchTitle: 'Switch Account',
    accountSignInDesc:
      'Sign in natively to sync your Liked Music, Playlists, Library Albums, Artists, and personalized Home feed.',
    accountSpotifyTitle: 'Spotify Account',
    accountSpotifyDesc:
      'Sign in natively without a browser extension to sync your Spotify playlists and Liked Songs into your local library.',
    accountSpotifySignIn: 'Sign in to Spotify',
    accountSpotifySignOut: 'Sign out',
    accountSpotifyConnected: 'Connected to Spotify',

    // Settings: Audio & DSP
    dspZeroTouchBadge: 'Bit-Exact Zero-Touch Bypass',
    dspActiveBadge: 'DSP Active',
    dspOutputDeviceTitle: 'Output Device',
    dspOutputDeviceDesc:
      'Select an active Windows WASAPI output endpoint dynamically without restarting.',
    dspSystemDefault: 'System Default (Windows)',
    dspDisconnected: 'Disconnected',
    dspCrossfadeTitle: 'Equal-Power Crossfade',
    dspCrossfadeDesc:
      'Smooth constant-power transition between tracks (0s = bit-exact gapless bypass).',
    dspLoudnessTitle: 'Loudness normalization',
    dspLoudnessDesc:
      "Automatically level track volume using YouTube Music's loudnessDb stream metadata.",
    dspSkipSilenceTitle: 'Skip silence',
    dspSkipSilenceDesc:
      'Automatically skip extended silent passages (< -60 dB for more than 1 second).',
    dspBalanceTitle: 'Balance',
    dspBalanceDesc: 'Adjust stereo Left / Right channel balance.',
    dspBalanceResetTitle: 'Reset balance to Center',
    dspEqTitle: '7-Band Equalizer',
    dspEqDesc:
      'Real-time 7-band IIR biquad EQ (-12 dB to +12 dB) with zero-allocation processing.',
    dspEqFlat: 'Flat',
    dspEqBassBoost: 'Bass Boost',
    dspEqVocal: 'Vocal',
    dspEqTreble: 'Treble',

    // Settings: Discord RPC
    discordTitle: 'Discord Rich Presence',
    discordDesc:
      'Enable Discord Rich Presence natively over Discord Desktop IPC without any browser extension.',
    discordConnected: 'Connected to Discord Desktop',
    discordDisabled: 'Disabled',
    discordNotDetected: 'Discord not detected',
    discordLosslessTitle: 'Show Hi-Res / Lossless quality in status',
    discordLosslessDesc:
      'Display audio format (e.g. FLAC 24-bit/96kHz • BitChord) on cover art hover when playing lossless audio.',
    discordClearOnPauseTitle: 'Clear presence when paused',
    discordClearOnPauseDesc:
      'Remove your listening activity immediately on pause instead of showing a paused status.',
    discordClientIdTitle: 'Custom Application Client ID',
    discordClientIdDesc:
      "Optional Discord Developer Application ID. Leave empty to use BitChord's default ({defaultId}).",

    // Settings: Appearance, Zoom, Language
    themeTitle: 'Theme',
    themeDesc: 'Layered frosted glass adapts over Windows 11 Mica / Acrylic vibrancy.',
    themeDark: 'Dark',
    themeLight: 'Light',
    themeSystem: 'System',
    zoomTitle: 'Zoom level',
    zoomSubtitle: 'Adjust native WebView2 interface scaling crisply across all panels.',
    zoomShortcutHint: 'Shortcuts',
    zoomDense: 'Dense',
    zoomDefault: 'Default',
    zoomSpacious: 'Spacious',
    zoomReset: 'Reset',
    languageTitle: 'App Language',
    languageDesc: 'Choose the interface language across the entire application.',
    languageIndonesian: 'Indonesian (Bahasa Indonesia)',
    languageEnglish: 'English',

    // Settings: Content Preferences
    prefMusicOnlyTitle: 'Prefer music-only version (ATV)',
    prefMusicOnlyDesc:
      'When enabled, prioritize official audio tracks (ATV) over music videos when playing YouTube Music items.',
    prefHideRecentsTitle: 'Hide Recents from Home',
    prefHideRecentsDesc: 'Hide the Recently Played / Listen Again shelf on the Home feed.',
    prefHideVideosTitle: 'Hide Videos from Home',
    prefHideVideosDesc: 'Hide music video shelves and video items from the Home feed.',
    prefHideTopPicksTitle: 'Hide Top Picks',
    prefHideTopPicksDesc: 'Hide Quick Picks / Top Picks shelves from the Home feed.',
    prefHideMoodsTitle: 'Hide Moods & Genres',
    prefHideMoodsDesc: 'Hide Moods & Genres shelves from the Home feed.',
    prefBlurLyricsTitle: 'Blur unfocused lyrics',
    prefBlurLyricsDesc:
      'Apply progressive blur to inactive lyric lines so the active singing line stays in focus.',

    // Settings: Lyrics Sources
    lyricsSourcesTitle: 'Lyrics Provider Priority',
    lyricsSourcesDesc:
      'Reorder or toggle all 11 lyrics providers used in the parallel race. Changes apply immediately on the next lookup.',
    lyricsSourcesReset: 'Default Order',
    lyricsSourcesMoveUp: 'Move up',
    lyricsSourcesMoveDown: 'Move down',
    lyricsSourcesEnabledCount: 'enabled',
    lyricsWordSync: 'Word Sync',
    lyricsLineSync: 'Line Sync',
    lyricsPlainText: 'Plain Text',

    // Settings: Local Music & Network Sources
    localIndexedTitle: 'Indexed Folders & Network Shares',
    localIndexedDesc:
      'Scans local Windows folders, SMB shares (\\\\server\\share), and WebDAV servers for FLAC, WAV, ALAC, MP3, M4A, Opus, and OGG files.',
    localEmptyList:
      'No local folders or network shares configured yet. Add a folder or SMB/WebDAV share below.',
    localTrackCount: '{count} tracks',
    localAddFolderTitle: 'Add Local Music Folder',
    localAddFolderDesc:
      'Browse for a Windows folder or enter a path (e.g. C:\\Users\\You\\Music) to scan for offline tracks.',
    localBrowseBtn: 'Browse',
    localAddFolderBtn: 'Add Folder',
    localFilterNonMusicTitle: 'Filter non-music audio',
    localFilterNonMusicDesc:
      'Hide audio clips shorter than 30 seconds so voice recordings and system sound effects do not clutter your music library.',
    localNetworkTitle: 'Configure SMB / WebDAV Network Share',
    localNetworkDesc:
      'Stream lossless libraries directly from your NAS or cloud WebDAV server via Symphonia & WASAPI.',
    localDisplayNamePlaceholder: 'Display Name (optional)',
    localUsernamePlaceholder: 'Username (optional)',
    localPasswordPlaceholder: 'Password (optional)',
    localSaveShareBtn: 'Save Network Share',
    localNoticeAdded: 'Added "{name}" and indexed {count} tracks{filtered}.',
    localNoticeConfigured: 'Configured {kind} share "{name}".',
    localNoticeScanned: 'Scanned {folders} sources: {count} tracks indexed{filtered}.',
    localNoticeFilteredSuffix: ' ({count} clips <30s hidden)',

    // Settings: Sources & Runtime
    runtimeAddonsTitle: 'External Lossless Add-ons',
    runtimeAddonsCount: '{count} installed HTTP/JSON manifest add-on(s)',
    runtimeManageAddonsBtn: 'Manage Add-ons',
    runtimeModeTitle: 'Lossless Add-on Resolution Mode',
    runtimeModeDesc:
      'Choose when lossless add-ons are queried. Never performs automatic mid-song upgrades.',
    runtimeModeBeforePlay: 'Resolve Before Play',
    runtimeModeBeforePlayDesc:
      'Resolve lossless streams from add-ons before playback starts.',
    runtimeModeManual: 'Manual / On-Demand',
    runtimeModeManualDesc:
      'Play YouTube Music immediately; upgrade manually via Stats for Nerds.',
    runtimeModeDisabled: 'YouTube Music Only',
    runtimeModeDisabledDesc:
      'Disable add-on lookups and always play directly from YouTube Music.',
    runtimeCoreEngine: 'Core Engine',
    runtimeInnertubeClient: 'InnerTube Client',

    // Settings: Backup & Restore
    backupReplaySummary: '{minutes} minutes listened · {plays} plays recorded this year.',
    backupReplayEmpty: 'View your local listening progress for the current year anytime.',
    backupOpenReplay: 'Open Replay',
    backupJsonTitle: 'Local Data Backup (JSON)',
    backupJsonDesc:
      'Export or restore your playback history, local playlists, installed add-ons, and app settings in a single JSON file.',
    backupExportBtn: 'Export data (JSON)',
    backupImportBtn: 'Import data (JSON)',
    backupExportedNotice: 'Backup exported as {file}.',
    backupImportedNotice:
      'Restored {history} history entries, {playlists} playlists, {addons} add-ons, and {settings} settings.',
  },
} as const;

export type I18nKey = keyof (typeof DICTIONARY)['en'];

export function translate(
  lang: AppLanguage,
  key: I18nKey,
  params?: Record<string, string | number>,
): string {
  let text: string = DICTIONARY[lang]?.[key] ?? DICTIONARY.en[key];
  if (params) {
    for (const [k, v] of Object.entries(params)) {
      text = text.replace(new RegExp(`\\{${k}\\}`, 'g'), String(v));
    }
  }
  return text;
}

export function useI18n() {
  const { data: prefs } = useUiContentPreferencesQuery();
  const lang: AppLanguage = prefs?.appLanguage === 'id' ? 'id' : 'en';
  const t = (key: I18nKey, params?: Record<string, string | number>) => translate(lang, key, params);
  return { lang, t };
}
