use bevy::{input::mouse::MouseWheel, prelude::*, ui::RelativeCursorPosition};

#[allow(unused)]
#[derive(Component, Clone, Debug)]
pub struct DebugConsole;

#[allow(unused)]
#[derive(Component, Clone, Debug)]
pub struct DebugConsoleContainer;

#[allow(unused)]
pub fn enable_debug_console(mut commands: Commands) {
    commands
        .spawn((
            DebugConsoleContainer,
            RelativeCursorPosition::default(),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(20.0),
                left: Val::Px(20.0),
                width: Val::Px(500.0),
                height: Val::Px(320.0),
                overflow: Overflow::scroll_y(),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            ScrollPosition::default(),
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.7)),
        ))
        .with_children(|parent| {
            parent.spawn((
                DebugConsole,
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(14.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

pub fn scroll_debug_console(
    mut mouse_wheel: MessageReader<MouseWheel>,
    mut query: Query<
        (&mut ScrollPosition, &RelativeCursorPosition, &ComputedNode),
        With<DebugConsoleContainer>,
    >,
) {
    for event in mouse_wheel.read() {
        for (mut scroll, cursor, computed) in &mut query {
            if !cursor.cursor_over {
                continue;
            }

            let max_scroll = ((computed.content_size().y - computed.size().y).max(0.0))
                * computed.inverse_scale_factor();

            scroll.y = (scroll.y - event.y * 30.0).clamp(0.0, max_scroll);
        }
    }
}

#[allow(unused)]
pub fn follow_latest_console_message(
    mut query: Query<(&ComputedNode, &mut ScrollPosition), With<DebugConsoleContainer>>,
) {
    for (computed, mut scroll) in &mut query {
        scroll.y = (computed.content_size().y - computed.size().y).max(0.0)
            * computed.inverse_scale_factor();
    }
}

#[allow(unused)]
pub fn console_log(
    msg: &str,
    color: Color,
    commands: &mut Commands,
    query: &Query<Entity, With<DebugConsole>>,
) {
    let Ok(console_entity) = query.single() else {
        println!(
            "DEBUG CONSOLE NOT ENABLED OR MISSING! COULDN'T LOG: '{}'",
            msg
        );
        return;
    };

    let timestamp = chrono::Local::now().format("%H:%M:%S%.3f");
    let prefix = format!("[{}] ", timestamp);

    commands.entity(console_entity).with_children(|parent| {
        parent.spawn((TextSpan::new(prefix), TextColor(Color::srgb(0.5, 0.5, 0.5))));

        parent.spawn((TextSpan::new(format!("{}\n", msg)), TextColor(color)));
    });
}
