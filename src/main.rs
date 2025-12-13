use std::str::FromStr;

use eyre::OptionExt;
use poise::serenity_prelude as serenity;
use sqlx::{SqliteConnection, SqlitePool, sqlite::SqliteConnectOptions};

#[derive(Debug)]
struct Data {
	pool: SqlitePool,
}

type Context<'a> = poise::Context<'a, Data, eyre::Error>;

#[tokio::main]
async fn main() -> eyre::Result<()> {
	color_eyre::install()?;
	if std::fs::exists(".env")? {
		dotenvy::dotenv()?;
	}

	let token = std::env::var("DISCORD_TOKEN")?;
	let intents = serenity::GatewayIntents::non_privileged();
	let pool = SqlitePool::connect_with(
		SqliteConnectOptions::from_str("sqlite://db.sqlite")?.create_if_missing(true),
	)
	.await?;
	sqlx::query(include_str!("./sql/init.sql"))
		.execute(&mut *pool.acquire().await?)
		.await?;

	let framework = poise::Framework::builder()
		.options(poise::FrameworkOptions {
			commands: vec![color()],
			..Default::default()
		})
		.setup(|ctx, _ready, framework| {
			Box::pin(async move {
				poise::builtins::register_globally(ctx, &framework.options().commands).await?;
				Ok(Data { pool })
			})
		})
		.build();

	println!("starting....");
	serenity::ClientBuilder::new(token, intents)
		.framework(framework)
		.await?
		.start()
		.await?;

	Ok(())
}

/// gets a user's color role id if it exists
async fn get_user_color_role_id(
	conn: &mut SqliteConnection,
	guild_id: serenity::GuildId,
	user_id: serenity::UserId,
) -> eyre::Result<Option<serenity::RoleId>> {
	let row: Option<(String,)> = sqlx::query_as(include_str!("./sql/role/select.sql"))
		.bind(user_id.to_string())
		.bind(guild_id.to_string())
		.fetch_optional(conn)
		.await?;
	if let Some((role_id,)) = row {
		Ok(Some(serenity::RoleId::from_str(&role_id)?))
	} else {
		Ok(None)
	}
}

/// helper to convert a css color string into a color for serenity
fn color_from_str(s: &str) -> eyre::Result<serenity::Colour> {
	let [r, g, b, _] = csscolorparser::parse(s)?.to_rgba8();
	Ok(serenity::Colour::from_rgb(r, g, b))
}

/// root command for all other color commands
#[poise::command(
	slash_command,
	guild_only,
	ephemeral,
	required_bot_permissions = "MANAGE_ROLES",
	category = "color",
	subcommands(
		"color_role",
		"color_role_toggle",
		"color_role_rename",
		"color_role_mentionable",
		"color_role_delete"
	),
	subcommand_required
)]
async fn color(_: Context<'_>) -> eyre::Result<()> {
	Ok(())
}

/// creates or edits a color role assigned to your user
///
/// fun fact: the colors can be any valid css color :3
#[poise::command(slash_command, ephemeral, rename = "role")]
async fn color_role(
	ctx: Context<'_>,
	#[description = "role name"]
	#[rename = "name"]
	role_name: Option<String>,
	#[description = "primary role color"]
	#[rename = "primary-color"]
	primary_color: String,
	#[description = "secondary role color"]
	#[rename = "secondary-color"]
	secondary_color: Option<String>,
	#[description = "tertiary role color"]
	#[rename = "tertiary-color"]
	tertiary_color: Option<String>,
) -> eyre::Result<()> {
	macro_rules! guild {
		() => {
			ctx.guild().ok_or_eyre("No guild found")
		};
	}
	let guild_id = guild!()?.id;
	let user = ctx.author();
	let mut colors = serenity::CreateRoleColours::new(color_from_str(&primary_color)?);
	if let Some(secondary_color) = secondary_color {
		colors = colors.secondary_colour(color_from_str(&secondary_color)?);
	}
	if let Some(tertiary_color) = tertiary_color {
		colors = colors.tertiary_colour(color_from_str(&tertiary_color)?);
	}
	let roles = guild_id.roles(ctx).await?;

	let mut conn = ctx.data().pool.acquire().await?;

	let role_id = get_user_color_role_id(&mut conn, guild_id, user.id).await?;
	let role = role_id.and_then(|role_id| roles.get(&role_id).cloned());
	let role = role
		.map(|role| {
			let mut role = serenity::EditRole::from_role(&role).colours(colors.clone());
			if let Some(role_name) = role_name.as_ref() {
				role = role.name(role_name);
			}
			role
		})
		.unwrap_or_else(|| {
			serenity::EditRole::new()
				.colours(colors)
				.name(role_name.unwrap_or_else(|| ctx.author().name.clone()))
		});

	if let Some(role_id) = role_id {
		guild_id.edit_role(ctx, role_id, role).await?;
		ctx.say("role edited!").await?;
	} else {
		let role = guild_id.create_role(ctx, role).await?;
		sqlx::query(include_str!("./sql/role/insert.sql"))
			.bind(user.id.to_string())
			.bind(guild_id.to_string())
			.bind(role.id.to_string())
			.execute(&mut *conn)
			.await?;
		let member = guild_id.member(ctx, user.id).await?;
		member.add_role(ctx, role.id).await?;
		ctx.say("role created!").await?;
	}

	Ok(())
}

/// toggles your color role on or off
#[poise::command(slash_command, ephemeral, rename = "toggle")]
async fn color_role_toggle(ctx: Context<'_>) -> eyre::Result<()> {
	let user = ctx.author();
	let guild_id = ctx.guild_id().ok_or_eyre("No guild found")?;
	let role_id = get_user_color_role_id(&mut *ctx.data().pool.acquire().await?, guild_id, user.id)
		.await?
		.ok_or_eyre("no color role found for this server")?;
	let member = guild_id.member(ctx, user.id).await?;
	if member.roles.contains(&role_id) {
		member.remove_role(ctx, role_id).await?;
		ctx.say("role removed!").await?;
	} else {
		member.add_role(ctx, role_id).await?;
		ctx.say("role added!").await?;
	}

	Ok(())
}

/// renames your role color if you have one
#[poise::command(slash_command, ephemeral, rename = "rename")]
async fn color_role_rename(
	ctx: Context<'_>,
	#[description = "the new name for the role"]
	#[rename = "name"]
	role_name: String,
) -> eyre::Result<()> {
	let user = ctx.author();
	let guild_id = ctx.guild_id().ok_or_eyre("No guild found")?;
	let role_id = get_user_color_role_id(&mut *ctx.data().pool.acquire().await?, guild_id, user.id)
		.await?
		.ok_or_eyre("no color role found for this server!")?;
	let role = serenity::EditRole::new().name(role_name);
	guild_id.edit_role(ctx, role_id, role).await?;
	ctx.say("role renamed!").await?;

	Ok(())
}

#[poise::command(slash_command, ephemeral, rename = "mentionable")]
async fn color_role_mentionable(
	ctx: Context<'_>,
	#[description = "makes your role mentionable or not"] mentionable: bool,
) -> eyre::Result<()> {
	let user = ctx.author();
	let guild_id = ctx.guild_id().ok_or_eyre("No guild found")?;
	let role_id = get_user_color_role_id(&mut *ctx.data().pool.acquire().await?, guild_id, user.id)
		.await?
		.ok_or_eyre("no color role found for this server!")?;
	let role = serenity::EditRole::new().mentionable(mentionable);
	guild_id.edit_role(ctx, role_id, role).await?;
	if mentionable {
		ctx.say("role is now mentionable!")
	} else {
		ctx.say("role is no longer mentionable!")
	}
	.await?;

	Ok(())
}

/// deletes your role color if you have one
#[poise::command(slash_command, ephemeral, rename = "delete")]
async fn color_role_delete(ctx: Context<'_>) -> eyre::Result<()> {
	let user = ctx.author();
	let guild_id = ctx.guild_id().ok_or_eyre("No guild found")?;
	let mut conn = ctx.data().pool.acquire().await?;
	let role_id = get_user_color_role_id(&mut conn, guild_id, user.id)
		.await?
		.ok_or_eyre("no color role found for this server!")?;
	guild_id.delete_role(ctx, role_id).await?;
	sqlx::query(include_str!("./sql/role/delete.sql"))
		.bind(guild_id.to_string())
		.bind(user.id.to_string())
		.bind(role_id.to_string())
		.execute(&mut *conn)
		.await?;
	ctx.say("role deleted!").await?;

	Ok(())
}
