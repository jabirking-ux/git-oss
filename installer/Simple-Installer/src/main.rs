use iced::widget::{
    button, checkbox, column, container, pick_list, progress_bar, radio, row, scrollable,
    text, text_input, Space,
};
use iced::{Element, Length, Task};

pub fn main() -> iced::Result {
    iced::application(SetupApp::default, SetupApp::update, SetupApp::view)
        .title("git-oss Setup")
        .window_size((500.0, 390.0))
        .run()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Information,
    Components,
    Editor,
    InitialBranch,
    PathEnv,
    Ssh,
    HttpsBackend,
    LineEndings,
    Terminal,
    PullBehavior,
    CredentialHelper,
    ExtraOptions,
    Installing,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorChoice {
    Notepad,
    VsCode,
    Vim,
    Nano,
    Sublime,
}

impl std::fmt::Display for EditorChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::Notepad => "Use Notepad as git-oss's default editor",
            Self::VsCode => "Use Visual Studio Code as git-oss's default editor",
            Self::Vim => "Use Vim as git-oss's default editor",
            Self::Nano => "Use the Nano editor by default",
            Self::Sublime => "Use Sublime Text as git-oss's default editor",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone)]
enum Message {
    Next,
    Back,
    Cancel,
    ToggleOnlyNew(bool),
    ToggleDesktopIcon(bool),
    ToggleExplorer(bool),
    ToggleLfs(bool),
    ToggleAssociate(bool),
    SelectEditor(EditorChoice),
    BranchMode(bool),
    BranchNameChanged(String),
    PathMode(u8),
    SshMode(u8),
    HttpsMode(u8),
    LineEndingMode(u8),
    TerminalMode(u8),
    PullMode(u8),
    CredMode(u8),
    ToggleFsCache(bool),
    ToggleSymlinks(bool),
    ToggleLaunch(bool),
    ToggleReleaseNotes(bool),
    InstallStep,
}

struct SetupApp {
    page: Page,
    only_new_options: bool,
    desktop_icon: bool,
    explorer_integration: bool,
    git_lfs: bool,
    associate_git: bool,
    editor: EditorChoice,
    override_branch: bool,
    branch_name: String,
    path_mode: u8,
    ssh_mode: u8,
    https_mode: u8,
    line_ending_mode: u8,
    terminal_mode: u8,
    pull_mode: u8,
    cred_mode: u8,
    fs_cache: bool,
    symlinks: bool,
    progress: f32,
    status_text: String,
    launch_after: bool,
    view_release_notes: bool,
}

impl Default for SetupApp {
    fn default() -> Self {
        Self {
            page: Page::Information,
            only_new_options: false,
            desktop_icon: false,
            explorer_integration: true,
            git_lfs: true,
            associate_git: true,
            editor: EditorChoice::Notepad,
            override_branch: false,
            branch_name: "main".to_owned(),
            path_mode: 1,
            ssh_mode: 0,
            https_mode: 1,
            line_ending_mode: 0,
            terminal_mode: 0,
            pull_mode: 0,
            cred_mode: 1,
            fs_cache: true,
            symlinks: true,
            progress: 0.0,
            status_text: "Preparing to install...".to_owned(),
            launch_after: false,
            view_release_notes: true,
        }
    }
}

impl SetupApp {
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Next => {
                self.page = match self.page {
                    Page::Information => Page::Components,
                    Page::Components => Page::Editor,
                    Page::Editor => Page::InitialBranch,
                    Page::InitialBranch => Page::PathEnv,
                    Page::PathEnv => Page::Ssh,
                    Page::Ssh => Page::HttpsBackend,
                    Page::HttpsBackend => Page::LineEndings,
                    Page::LineEndings => Page::Terminal,
                    Page::Terminal => Page::PullBehavior,
                    Page::PullBehavior => Page::CredentialHelper,
                    Page::CredentialHelper => Page::ExtraOptions,
                    Page::ExtraOptions => {
                        self.progress = 0.0;
                        self.status_text = "Extracting C:\\Program Files\\git-oss\\bin\\git-oss.exe".to_owned();
                        return Task::done(Message::InstallStep);
                    }
                    Page::Installing => Page::Finished,
                    Page::Finished => std::process::exit(0),
                };
            }
            Message::Back => {
                self.page = match self.page {
                    Page::Components => Page::Information,
                    Page::Editor => Page::Components,
                    Page::InitialBranch => Page::Editor,
                    Page::PathEnv => Page::InitialBranch,
                    Page::Ssh => Page::PathEnv,
                    Page::HttpsBackend => Page::Ssh,
                    Page::LineEndings => Page::HttpsBackend,
                    Page::Terminal => Page::LineEndings,
                    Page::PullBehavior => Page::Terminal,
                    Page::CredentialHelper => Page::PullBehavior,
                    Page::ExtraOptions => Page::CredentialHelper,
                    other => other,
                };
            }
            Message::Cancel => std::process::exit(0),
            Message::ToggleOnlyNew(v) => self.only_new_options = v,
            Message::ToggleDesktopIcon(v) => self.desktop_icon = v,
            Message::ToggleExplorer(v) => self.explorer_integration = v,
            Message::ToggleLfs(v) => self.git_lfs = v,
            Message::ToggleAssociate(v) => self.associate_git = v,
            Message::SelectEditor(e) => self.editor = e,
            Message::BranchMode(v) => self.override_branch = v,
            Message::BranchNameChanged(s) => self.branch_name = s,
            Message::PathMode(v) => self.path_mode = v,
            Message::SshMode(v) => self.ssh_mode = v,
            Message::HttpsMode(v) => self.https_mode = v,
            Message::LineEndingMode(v) => self.line_ending_mode = v,
            Message::TerminalMode(v) => self.terminal_mode = v,
            Message::PullMode(v) => self.pull_mode = v,
            Message::CredMode(v) => self.cred_mode = v,
            Message::ToggleFsCache(v) => self.fs_cache = v,
            Message::ToggleSymlinks(v) => self.symlinks = v,
            Message::ToggleLaunch(v) => self.launch_after = v,
            Message::ToggleReleaseNotes(v) => self.view_release_notes = v,
            Message::InstallStep => {
                self.page = Page::Installing;
                self.progress = 1.0;
                self.status_text = "Completed installation of git-oss.".to_owned();
                self.page = Page::Finished;
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let (title, subtitle) = match self.page {
            Page::Information => ("Information", "Please read the following important information before continuing."),
            Page::Components => ("Select Components", "Which components should be installed?"),
            Page::Editor => ("Choosing the default editor used by git-oss", "Which editor would you like git-oss to use?"),
            Page::InitialBranch => ("Adjusting the name of the initial branch in new repositories", "What would you like git-oss to name the initial branch after \"git-oss init\"?"),
            Page::PathEnv => ("Adjusting your PATH environment", "How would you like to use git-oss from the command line?"),
            Page::Ssh => ("Choosing the SSH executable", "Which Secure Shell client program would you like git-oss to use?"),
            Page::HttpsBackend => ("Choosing HTTPS transport backend", "Which SSL/TLS library would you like git-oss to use for HTTPS connections?"),
            Page::LineEndings => ("Configuring the line ending conversions", "How should git-oss treat line endings in text files?"),
            Page::Terminal => ("Configuring the terminal emulator", "Which terminal emulator do you want to use?"),
            Page::PullBehavior => ("Choose the default behavior of `git-oss pull`", "Pulling attempts a fast-forward first."),
            Page::CredentialHelper => ("Choose a credential helper", "Which credential helper should be configured?"),
            Page::ExtraOptions => ("Configuring extra options", "Which features would you like to enable?"),
            Page::Installing => ("Installing", "Please wait while Setup installs git-oss on your computer."),
            Page::Finished => ("Completing the git-oss Setup Wizard", "Setup has finished installing git-oss on your computer."),
        };

        let header = container(
            column![text(title).size(15), text(subtitle).size(12)]
                .spacing(4)
                .padding(12),
        )
        .width(Length::Fill);

        let body: Element<'_, Message> = match self.page {
            Page::Information => scrollable(column![
                text("MIT / Apache-2.0 License").size(16),
                text("git-oss is an independently engineered, open-source Git reconstruction written in Rust.\n\nDual-licensed under MIT or Apache-2.0.").size(12),
            ].spacing(10)).height(Length::Fill).into(),

            Page::Components => column![
                checkbox(self.desktop_icon).label("On the Desktop").on_toggle(Message::ToggleDesktopIcon),
                checkbox(self.explorer_integration).label("Windows Explorer integration").on_toggle(Message::ToggleExplorer),
                checkbox(self.git_lfs).label("Git LFS (Large File Support)").on_toggle(Message::ToggleLfs),
                checkbox(self.associate_git).label("Associate .git* configuration files with default editor").on_toggle(Message::ToggleAssociate),
            ].spacing(8).height(Length::Fill).into(),

            Page::Editor => column![
                pick_list(
                    [EditorChoice::Notepad, EditorChoice::VsCode, EditorChoice::Vim, EditorChoice::Nano, EditorChoice::Sublime],
                    Some(self.editor),
                    Message::SelectEditor
                ).width(Length::Fill)
            ].spacing(10).height(Length::Fill).into(),

            Page::InitialBranch => column![
                radio("Let git-oss decide (default: \"main\")", false, Some(self.override_branch), Message::BranchMode),
                radio("Override the default branch name for new repositories", true, Some(self.override_branch), Message::BranchMode),
                text_input("main", &self.branch_name).on_input(Message::BranchNameChanged),
            ].spacing(8).height(Length::Fill).into(),

            Page::PathEnv => column![
                radio("Use git-oss from Bash only", 0, Some(self.path_mode), Message::PathMode),
                radio("git-oss from the command line and also from 3rd-party software (Recommended)", 1, Some(self.path_mode), Message::PathMode),
                radio("Use git-oss and optional Unix tools from the Command Prompt", 2, Some(self.path_mode), Message::PathMode),
            ].spacing(8).height(Length::Fill).into(),

            Page::Ssh => column![
                radio("Use bundled OpenSSH", 0, Some(self.ssh_mode), Message::SshMode),
                radio("Use external OpenSSH", 1, Some(self.ssh_mode), Message::SshMode),
            ].spacing(8).height(Length::Fill).into(),

            Page::HttpsBackend => column![
                radio("Use the OpenSSL library", 0, Some(self.https_mode), Message::HttpsMode),
                radio("Use the native Windows Secure Channel library", 1, Some(self.https_mode), Message::HttpsMode),
            ].spacing(8).height(Length::Fill).into(),

            Page::LineEndings => column![
                radio("Checkout Windows-style, commit Unix-style line endings", 0, Some(self.line_ending_mode), Message::LineEndingMode),
                radio("Checkout as-is, commit Unix-style line endings", 1, Some(self.line_ending_mode), Message::LineEndingMode),
                radio("Checkout as-is, commit as-is", 2, Some(self.line_ending_mode), Message::LineEndingMode),
            ].spacing(8).height(Length::Fill).into(),

            Page::Terminal => column![
                radio("Use MinTTY (the default terminal)", 0, Some(self.terminal_mode), Message::TerminalMode),
                radio("Use Windows' default console window", 1, Some(self.terminal_mode), Message::TerminalMode),
            ].spacing(8).height(Length::Fill).into(),

            Page::PullBehavior => column![
                radio("Merge (fast-forward or merge commit)", 0, Some(self.pull_mode), Message::PullMode),
                radio("Rebase", 1, Some(self.pull_mode), Message::PullMode),
                radio("Fast-forward only", 2, Some(self.pull_mode), Message::PullMode),
            ].spacing(8).height(Length::Fill).into(),

            Page::CredentialHelper => column![
                radio("Git Credential Manager", 0, Some(self.cred_mode), Message::CredMode),
                radio("None", 1, Some(self.cred_mode), Message::CredMode),
            ].spacing(8).height(Length::Fill).into(),

            Page::ExtraOptions => column![
                checkbox(self.fs_cache).label("Enable file system caching").on_toggle(Message::ToggleFsCache),
                checkbox(self.symlinks).label("Enable symbolic links").on_toggle(Message::ToggleSymlinks),
            ].spacing(8).height(Length::Fill).into(),

            Page::Installing => column![
                text(&self.status_text).size(12),
                progress_bar(0.0..=1.0, self.progress),
            ].spacing(10).height(Length::Fill).into(),

            Page::Finished => column![
                text("Click Finish to exit Setup.").size(13),
                checkbox(self.launch_after).label("Launch git-oss").on_toggle(Message::ToggleLaunch),
                checkbox(self.view_release_notes).label("View Release Notes").on_toggle(Message::ToggleReleaseNotes),
            ].spacing(8).height(Length::Fill).into(),
        };

        let next_label = match self.page {
            Page::ExtraOptions => "Install",
            Page::Finished => "Finish",
            _ => "Next",
        };

        let mut footer = row![
            checkbox(self.only_new_options).label("Only show new options").on_toggle(Message::ToggleOnlyNew),
            Space::new().width(Length::Fill),
        ]
        .spacing(8);

        if self.page != Page::Information && self.page != Page::Installing && self.page != Page::Finished {
            footer = footer.push(button("Back").on_press(Message::Back));
        }
        if self.page != Page::Installing {
            footer = footer.push(button(next_label).on_press(Message::Next));
        }
        if self.page != Page::Finished {
            footer = footer.push(button("Cancel").on_press(Message::Cancel));
        }

        column![header, container(body).padding(14).height(Length::Fill), container(footer).padding(10)]
            .into()
    }
}
