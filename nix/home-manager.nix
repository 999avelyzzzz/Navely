# Home Manager module for Navely.
#
# Every setting of the app can be declared here. The module writes the values
# to ~/Navely/settings.json, the file the app reads and writes. The file stays
# writable, so a change made in the app is kept until the next rebuild.
{ config, lib, pkgs, ... }:

let
  inherit (lib) mkIf mkOption types;

  cfg = config.programs.navely;

  sessionType = types.submodule {
    options = {
      name = mkOption {
        type = types.str;
        default = "";
        description = "Label of the session in the settings.";
      };
      url = mkOption {
        type = types.str;
        default = "";
        example = "http://192.168.0.5:9992";
        description = "Address of the Navidrome server.";
      };
      username = mkOption {
        type = types.str;
        default = "";
        description = "User name on the server.";
      };
      password = mkOption {
        type = types.str;
        default = "";
        description = "Password of the user.";
      };
    };
  };

  sessionCount = builtins.length cfg.sessions;
  activeIndex =
    if sessionCount == 0 then 0 else lib.min cfg.activeSession (sessionCount - 1);
  activeSession = if sessionCount == 0 then null else builtins.elemAt cfg.sessions activeIndex;

  # The app keeps the live server fields equal to the active session.
  serverUrl = if activeSession != null then activeSession.url else cfg.server.url;
  serverUser = if activeSession != null then activeSession.username else cfg.server.username;
  serverPassword = if activeSession != null then activeSession.password else cfg.server.password;

  settings = {
    server_url = serverUrl;
    username = serverUser;
    password = serverPassword;
    sessions = map (session: {
      inherit (session) name url username password;
    }) cfg.sessions;
    active_session = activeIndex;
    theme = cfg.theme;
    accent = cfg.accent;
    bg_tone = cfg.bgTone;
    radius = cfg.radius;
    font_scale = cfg.fontScale;
    cover_art = cfg.coverArt;
    borders = cfg.borders;
    compact = cfg.compact;
    text_case = cfg.textCase;
    font_sans = cfg.fontSans;
    font_mono = cfg.fontMono;
    volume = cfg.volume;
    transcode = cfg.transcode;
    bitrate = cfg.bitrate;
    demo = cfg.demo;
    cache_limit_mb = cfg.cacheLimitMb;
    stats_path = cfg.statsPath;
  };

  settingsJson = pkgs.writeText "navely-settings.json" (builtins.toJSON settings);
in
{
  options.programs.navely = {
    enable = lib.mkEnableOption "Navely, a Navidrome player";

    package = mkOption {
      type = types.package;
      default = pkgs.callPackage ./package.nix { };
      defaultText = lib.literalExpression "pkgs.callPackage ./package.nix { }";
      description = "The Navely package to install.";
    };

    server = {
      url = mkOption {
        type = types.str;
        default = "";
        example = "http://192.168.0.5:9992";
        description = ''
          Address of the server. Used when `sessions` is empty; otherwise the
          address of the active session wins.
        '';
      };
      username = mkOption {
        type = types.str;
        default = "";
        description = "User name of the active session.";
      };
      password = mkOption {
        type = types.str;
        default = "";
        description = "Password of the active session.";
      };
    };

    sessions = mkOption {
      type = types.listOf sessionType;
      default = [ ];
      description = ''
        Saved servers. When the list is empty, the app makes one session from
        `server.url`, `server.username` and `server.password`.
      '';
    };

    activeSession = mkOption {
      type = types.ints.unsigned;
      default = 0;
      description = "Index in `sessions` of the session the app starts with.";
    };

    theme = mkOption {
      type = types.enum [ "Tui" "Gui" "Noctalia" ];
      default = "Tui";
      description = "Look of the app.";
    };

    accent = mkOption {
      type = types.addCheck (types.listOf (types.ints.between 0 255)) (list: builtins.length list == 3);
      default = [ 182 108 126 ];
      example = [ 182 108 126 ];
      description = "Accent color as three numbers: red, green and blue.";
    };

    bgTone = mkOption {
      type = types.ints.between 0 255;
      default = 0;
      description = "Tone of the background color.";
    };

    radius = mkOption {
      type = types.float;
      default = 12.0;
      description = "Corner radius of the cards, in pixels.";
    };

    fontScale = mkOption {
      type = types.float;
      default = 1.0;
      description = "Text size multiplier.";
    };

    coverArt = mkOption {
      type = types.bool;
      default = true;
      description = "Show cover art.";
    };

    borders = mkOption {
      type = types.bool;
      default = true;
      description = "Draw borders around the cards.";
    };

    compact = mkOption {
      type = types.bool;
      default = false;
      description = "Use the compact layout.";
    };

    textCase = mkOption {
      type = types.enum [ "Lower" "Title" "Upper" ];
      default = "Title";
      description = "Case of the labels.";
    };

    fontSans = mkOption {
      type = types.str;
      default = "";
      description = "Family name of the text font. Empty means the default font.";
    };

    fontMono = mkOption {
      type = types.str;
      default = "";
      description = "Family name of the mono font. Empty means the default font.";
    };

    volume = mkOption {
      type = types.float;
      default = 0.8;
      description = "Start volume, from 0.0 to 1.0.";
    };

    transcode = mkOption {
      type = types.bool;
      default = true;
      description = "Ask the server to transcode the streams.";
    };

    bitrate = mkOption {
      type = types.ints.positive;
      default = 320;
      description = "Bitrate of the transcoded streams, in kbit/s.";
    };

    demo = mkOption {
      type = types.bool;
      default = false;
      description = "Use the demo library instead of a server.";
    };

    cacheLimitMb = mkOption {
      type = types.ints.positive;
      default = 256;
      description = "Limit of the cover cache, in megabytes.";
    };

    statsPath = mkOption {
      type = types.str;
      default = "~/Navely/stats.json";
      description = "File that holds the play history behind the year stats.";
    };
  };

  config = mkIf cfg.enable {
    home.packages = [ cfg.package ];

    home.activation.navelySettings = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      target="$HOME/Navely/settings.json"
      run mkdir -p "$HOME/Navely"
      if ! cmp -s ${settingsJson} "$target"; then
        run install -m 600 ${settingsJson} "$target"
      fi
    '';
  };
}
