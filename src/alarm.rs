//! An alarm handed to Windows to raise, so that it rings even if this program
//! has been closed by then.

use std::time::SystemTime;

use anyhow::Result;

#[cfg(windows)]
mod system {
    use std::time::{SystemTime, UNIX_EPOCH};

    use anyhow::{Context, Result, bail};
    use windows::{
        Data::Xml::Dom::XmlDocument,
        Foundation::DateTime,
        UI::Notifications::{
            NotificationSetting, ScheduledToastNotification, ToastNotificationManager,
            ToastNotifier,
        },
        core::HSTRING,
    };

    /// The name Windows knows this program by.
    const APP: &str = "UmaHelper";

    fn notifier() -> Result<ToastNotifier> {
        // A program that isn't installed has to register its name itself.
        windows_registry::CURRENT_USER
            .create(format!(r"Software\Classes\AppUserModelId\{APP}"))
            .and_then(|key| key.set_string("DisplayName", APP))
            .context("couldn't register with Windows")?;
        Ok(ToastNotificationManager::CreateToastNotifierWithId(
            &HSTRING::from(APP),
        )?)
    }

    /// Windows counts in ten-millionths of a second from 1601.
    fn date(at: SystemTime) -> Result<DateTime> {
        let since = at.duration_since(UNIX_EPOCH)?;
        let ticks = (since.as_secs() + 11_644_473_600) * 10_000_000;
        Ok(DateTime {
            UniversalTime: ticks.try_into()?,
        })
    }

    pub fn set(tag: &str, at: SystemTime, title: &str, text: &str) -> Result<()> {
        cancel(tag)?;
        // An "alarm" stays on screen and keeps ringing until dismissed. The
        // words are this program's own, so they need no escaping.
        let xml = XmlDocument::new()?;
        xml.LoadXml(&HSTRING::from(format!(
            r#"<toast scenario="alarm">
              <visual><binding template="ToastGeneric">
                <text>{title}</text><text>{text}</text>
              </binding></visual>
              <actions>
                <action activationType="system" arguments="dismiss" content="Dismiss"/>
              </actions>
              <audio src="ms-winsoundevent:Notification.Looping.Alarm" loop="true"/>
            </toast>"#
        )))?;
        let toast = ScheduledToastNotification::CreateScheduledToastNotification(&xml, date(at)?)?;
        toast.SetTag(&HSTRING::from(tag))?;
        let notifier = notifier()?;
        // Not every version of Windows can say before the first notification.
        if let Ok(setting) = notifier.Setting()
            && setting != NotificationSetting::Enabled
        {
            bail!("notifications are turned off in Windows settings");
        }
        notifier.AddToSchedule(&toast)?;
        Ok(())
    }

    pub fn cancel(tag: &str) -> Result<()> {
        let notifier = notifier()?;
        for toast in notifier.GetScheduledToastNotifications()? {
            if toast.Tag()? == tag {
                notifier.RemoveFromSchedule(&toast)?;
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod system {
    use std::time::SystemTime;

    use anyhow::{Result, bail};

    pub fn set(_: &str, _: SystemTime, _: &str, _: &str) -> Result<()> {
        bail!("alarms need Windows")
    }

    pub fn cancel(_: &str) -> Result<()> {
        Ok(())
    }
}

/// Sets the alarm called `tag`, replacing any already set under that name.
pub fn set(tag: &str, at: SystemTime, title: &str, text: &str) -> Result<()> {
    system::set(tag, at, title, text)
}

pub fn cancel(tag: &str) -> Result<()> {
    system::cancel(tag)
}
