import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const APP = 'io.github.catcursor.Pointer';
const BUTTONS = 0x700; // left, middle and right, the only modifier bits that are sent

export default class CatCursorPointer extends Extension {
    enable() {
        this._timer = 0;
        this._watch = Gio.bus_watch_name(Gio.BusType.SESSION, APP, Gio.BusNameWatcherFlags.NONE,
            (bus, _name, owner) => this._start(bus, owner), () => this._stop());
    }

    disable() {
        Gio.bus_unwatch_name(this._watch);
        this._stop();
    }

    _start(bus, owner) {
        this._stop();
        let was = '';
        this._timer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 16, () => {
            const [x, y, mods] = global.get_pointer();
            const now = [x, y, mods & BUTTONS, global.stage.width, global.stage.height];
            if (now.join() !== was) {
                was = now.join();
                bus.emit_signal(owner, '/Pointer', APP, 'Motion', new GLib.Variant('(iiuii)', now)); // to the app only
            }
            return GLib.SOURCE_CONTINUE;
        });
    }

    _stop() {
        if (this._timer)
            GLib.source_remove(this._timer);
        this._timer = 0;
    }
}
