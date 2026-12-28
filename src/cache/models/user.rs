use twilight_model::{user::User, util::ImageHash};

pub struct CachedUser {
    pub is_bot: bool,
    pub name: String,
    pub global_name: Option<String>,
    pub avatar_hash: Option<ImageHash>,
}

impl From<&User> for CachedUser {
    fn from(user: &User) -> Self {
        Self {
            is_bot: user.bot,
            name: user.name.clone(),
            global_name: user.global_name.clone(),
            avatar_hash: user.avatar,
        }
    }
}

impl From<User> for CachedUser {
    fn from(user: User) -> Self {
        Self {
            is_bot: user.bot,
            name: user.name,
            global_name: user.global_name,
            avatar_hash: user.avatar,
        }
    }
}

impl CachedUser {
    pub fn display_name(&self) -> &str {
        self.global_name.as_deref().unwrap_or(&self.name)
    }
}

#[test]
fn display_name_falls_back_to_username() -> serde_json::Result<()> {
    let mut user: User = serde_json::from_str(
        r#"{"id":"123","username":"alex_7","discriminator":"0","global_name":"Alex Smith"}"#,
    )?;
    assert_eq!(CachedUser::from(&user).display_name(), "Alex Smith");
    assert_eq!(CachedUser::from(user.clone()).display_name(), "Alex Smith");
    user.global_name = None;
    assert_eq!(CachedUser::from(user).display_name(), "alex_7");
    Ok(())
}
