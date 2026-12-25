//! Reading and writing the config file for an open tool (rules 10 and 12). Only [`ToolPanel::write_file`] writes it.

use super::ToolPanel;
use crate::config::ConfigWatch;
use crate::launch::{HostClock, LiveSession, ProfileStore};
use game::Game;
use serde_json::Value;
use tools::ApplyError;

fn parsed(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

impl<G: Game> ToolPanel<G> {
    /// Answers [`super::Ask::Apply`]: reads the file again, puts the unapplied edits in, asks the game whether it accepts
    /// the result, and replaces the file. On an error the file is as it was and the edits stay unapplied. `true` when the
    /// panel closes now.
    pub fn write_file<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: &mut ConfigWatch,
    ) -> bool {
        let written = self.try_write(live, watch);
        self.applied(written.as_ref().map_err(String::clone))
    }

    fn try_write<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: &mut ConfigWatch,
    ) -> Result<Value, String> {
        let path = watch.path().ok_or("there is no config file")?.to_path_buf();
        let was = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let new = match self.file_text(&was) {
            // The next poll would have found this change.
            Err(ApplyError::Changed(_)) => {
                self.file_changed(live, parsed(&was));
                self.file_text(&was)
            }
            new => new,
        };
        let new = new.map_err(|e| e.to_string())?;
        let file = parsed(&new)?;
        live.check_config(&file).map_err(|e| e.to_string())?;
        watch.wrote(tools::replace(&path, &was, &new).map_err(|e| e.to_string())?);
        Ok(file)
    }

    /// Takes in a change on disk, if there is one since `watch` was last asked, in place of its restart.
    pub fn poll_file<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        watch: &mut ConfigWatch,
    ) {
        if let Some(text) = watch.changed_text() {
            self.file_changed(live, text.and_then(|text| parsed(&text)));
        }
    }
}
