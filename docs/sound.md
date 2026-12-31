# Sound

PipeWire runs in a container of its own next to your desktop, `/etc/containers/systemd/users/sound.container`, from login to logout, as you. It has the sound cards; your desktop has only its sockets, in the usual places, so programs notice nothing. `pavucontrol`, `wpctl` and your desktop's volume keys work as ever. The volume is remembered in your home. A PipeWire of your own system's image does not start, whatever its version.

On Macs the container also has what their speakers need (`asahi-audio`). What protects the speakers from too much heat, `speakersafetyd`, is not in it: that is the host's, and Fedora Asahi's images have it.

PipeWire runs without real-time priority: the base has no rtkit. If sound stutters on a busy machine, that is a place to look.
