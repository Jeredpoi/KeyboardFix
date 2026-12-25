//! Настройки: простой `ключ=значение`, чтобы не тащить парсеры.

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub enabled: bool,
    pub layout: bool,
    /// Исправлять, не дожидаясь пробела.
    pub live: bool,
    pub capitals: bool,
    /// Знаки внутри текста: запятые, тире, дефисы, концы фраз.
    pub commas: bool,
    /// Ставить "?", когда после вопроса перестали печатать.
    pub ask: bool,
    /// Запоминать исправления пользователя.
    pub learn: bool,
    pub double_space: bool,
    pub enter_end: bool,
    pub cap_after_click: bool,
    pub double_shift: bool,
    /// Программы, где ничего не исправляется само.
    pub exclude: Vec<String>,
    /// Мессенджеры: после клика - новое сообщение, Enter - отправка.
    pub messengers: Vec<String>,
}

const EXCLUDE: &str = "windowsterminal.exe,cmd.exe,conhost.exe,openconsole.exe,powershell.exe,pwsh.exe,wezterm-gui.exe,alacritty.exe,mintty.exe,putty.exe,code.exe,cursor.exe,devenv.exe,idea64.exe,pycharm64.exe,webstorm64.exe,rustrover64.exe,clion64.exe,rider64.exe,goland64.exe,phpstorm64.exe,studio64.exe,sublime_text.exe,notepad++.exe,mstsc.exe,vmware.exe,virtualboxvm.exe,anydesk.exe,keepass.exe,keepassxc.exe,1password.exe,bitwarden.exe,regedit.exe,explorer.exe,searchhost.exe,startmenuexperiencehost.exe";
const MESSENGERS: &str = "telegram.exe,ayugram.exe,64gram.exe,whatsapp.exe,whatsapp.root.exe,discord.exe,viber.exe,slack.exe,ms-teams.exe,teams.exe,vk.exe,vk messenger.exe,skype.exe,signal.exe,element.exe,max.exe";

fn list(s: &str) -> Vec<String> {
    s.split(',').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            layout: true,
            live: true,
            capitals: true,
            commas: true,
            ask: true,
            learn: true,
            double_space: true,
            enter_end: true,
            cap_after_click: false,
            double_shift: false,
            exclude: list(EXCLUDE),
            messengers: list(MESSENGERS),
        }
    }
}

impl Config {
    pub fn flags(&mut self) -> [(&'static str, &mut bool); 11] {
        [
            ("enabled", &mut self.enabled),
            ("layout", &mut self.layout),
            ("live", &mut self.live),
            ("capitals", &mut self.capitals),
            ("commas", &mut self.commas),
            ("ask", &mut self.ask),
            ("learn", &mut self.learn),
            ("double_space", &mut self.double_space),
            ("enter_end", &mut self.enter_end),
            ("cap_after_click", &mut self.cap_after_click),
            ("double_shift", &mut self.double_shift),
        ]
    }

    pub fn parse(text: &str) -> Self {
        let mut cfg = Self::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "exclude" => cfg.exclude = list(v),
                "messengers" => cfg.messengers = list(v),
                _ => {
                    for (name, flag) in cfg.flags() {
                        if name == k {
                            *flag = v == "1";
                        }
                    }
                }
            }
        }
        cfg
    }

    pub fn render(&self) -> String {
        let mut out = String::from("# KeyboardFix: 1 - вкл, 0 - выкл. Удобнее менять в окне программы.\r\n");
        for (name, flag) in self.clone().flags() {
            out += &format!("{name}={}\r\n", u8::from(*flag));
        }
        out + &format!("exclude={}\r\nmessengers={}\r\n", self.exclude.join(","), self.messengers.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut c = Config { commas: false, ..Config::default() };
        c.exclude.push("игра.exe".into());
        assert_eq!(Config::parse(&c.render()), c);
        assert!(!Config::parse("мусор\nlayout=0").layout);
    }
}
