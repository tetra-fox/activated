# the home manager module: services.activated runs the overlay as the user's own service, a
# systemd user unit bound to the wayland session on linux and a launchd agent on macos
{self}: {
  config,
  lib,
  pkgs,
  ...
}: let
  inherit (lib) mkOption types literalExpression;
  cfg = config.services.activated;
  target = config.wayland.systemd.target;

  # an unset option passes no flag, so the binary keeps the only copy of its defaults
  flag = name: value: lib.optionals (value != null) ["--${name}" (toString value)];
  arguments =
    [(lib.getExe cfg.package)]
    ++ flag "title" cfg.title
    ++ flag "body" cfg.body
    ++ flag "font" cfg.font
    ++ flag "font-index" cfg.fontIndex
    ++ lib.optionals (cfg.output != []) ["--output" (lib.concatStringsSep "," cfg.output)]
    ++ flag "high-contrast" cfg.highContrast;

  # systemd expands % and $ in ExecStart, which free text may contain. a script takes only
  # shell quoting
  start = pkgs.writeShellScript "activated" "exec ${lib.escapeShellArgs arguments}";
in {
  options.services.activated = {
    enable = lib.mkEnableOption "the \"Activate Windows\" watermark overlay";

    package = mkOption {
      type = types.package;
      default = pkgs.activated or self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = literalExpression "pkgs.activated";
      description = "The activated package to run.";
    };

    title = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "Activate Linux";
      description = "The first line. The Windows text when null.";
    };

    body = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "Go to Settings to activate Linux.";
      description = "The second line. The Windows text when null.";
    };

    font = mkOption {
      type = types.nullOr types.path;
      default = null;
      example = "/mnt/windows/Windows/Fonts/segoeui.ttf";
      description = ''
        The font file to draw with. When null the Segoe UI family is looked up among the
        system's fonts, and the system's default font is used when Segoe UI is not installed.
      '';
    };

    fontIndex = mkOption {
      type = types.nullOr types.ints.u16;
      default = null;
      example = 1;
      description = ''
        The number of the font inside `font` when that file holds several, as a `.ttc` does.
        They count from 0, which is also what null gives.
      '';
    };

    output = mkOption {
      # one name on its own is taken as a list of one
      type = types.coercedTo types.str lib.singleton (types.listOf types.str);
      default = [];
      example = ["DP-1" "HDMI-A-1"];
      description = ''
        The names of the outputs to show on, on macOS as System Settings lists them. The name
        `all` stands for every output. When empty the primary output is used where the system
        tells which one that is, and the first output elsewhere.
      '';
    };

    highContrast = mkOption {
      type = types.nullOr (types.enum ["off" "on" "auto"]);
      default = null;
      example = "on";
      description = ''
        Whether to draw fully opaque, as Windows does in high contrast mode. With `auto` the
        system's contrast setting decides, which is also what null gives.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        # the binary takes --font-index only next to --font
        assertion = cfg.fontIndex == null || cfg.font != null;
        message = "services.activated.fontIndex needs services.activated.font to be set";
      }
    ];

    systemd.user.services.activated = lib.mkIf pkgs.stdenv.hostPlatform.isLinux {
      Unit = {
        Description = "Activate Windows watermark";
        PartOf = [target];
        After = [target];
        ConditionEnvironment = "WAYLAND_DISPLAY";
      };
      Service = {
        ExecStart = start;
        Restart = "on-failure";
        # systemd gives up after 5 starts in 10 seconds. more than 2 seconds apart
        # they never add up to that, so the service keeps trying while the session lasts
        RestartSec = 3;
      };
      Install.WantedBy = [target];
    };

    launchd.agents.activated = lib.mkIf pkgs.stdenv.hostPlatform.isDarwin {
      enable = true;
      config = {
        ProgramArguments = arguments;
        # started again only after a failed exit, as the systemd unit is
        KeepAlive.SuccessfulExit = false;
        RunAtLoad = true;
      };
    };
  };
}
