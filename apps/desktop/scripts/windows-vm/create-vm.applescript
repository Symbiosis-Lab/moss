-- UTM VM creation script for moss-win11
-- Creates a Windows 11 ARM64 VM on macOS using UTM

use AppleScript version "2.4"
use scripting additions

on run argv
    -- Configuration variables (overridable via argv for testing:
    -- name, disk size MB, iso1 path, iso2 path)
    set vmName to "moss-win11"
    set vmMemory to 8192 -- in MB
    set vmCPUCores to 8
    set vmDiskSize to 81920 -- in MB
    set isoWin11 to (system attribute "HOME") & "/VMs/iso/Win11_ARM64.iso"
    set isoTools to (system attribute "HOME") & "/VMs/iso/moss-guest-tools.iso"

    if (count of argv) ≥ 1 then set vmName to item 1 of argv
    if (count of argv) ≥ 2 then set vmDiskSize to (item 2 of argv) as integer
    if (count of argv) ≥ 3 then set isoWin11 to item 3 of argv
    if (count of argv) ≥ 4 then set isoTools to item 4 of argv

    set isoWin11File to POSIX file isoWin11
    set isoToolsFile to POSIX file isoTools

    tell application "UTM"
        activate

        -- Create the virtual machine with the full configuration in one call:
        -- two removable USB CD drives (install media + guest tools), an
        -- 81920 MB NVMe disk, an emulated network with a TCP port forward
        -- from this Mac's own 127.0.0.1:2222 to 22 (with no host address UTM
        -- listens on every interface), and a virtio-ramfb display.
        --
        -- The port forward below has no "protocol:TCP" property: UTM's
        -- dictionary defines a "TCP" enumerator on "network protocol" and a
        -- same-spelled "tcp" enumerator on the unrelated "serial interface"
        -- type, and AppleScript resolves a bare enumerator term
        -- case-insensitively, so "TCP" binds to the wrong one and the whole
        -- configuration record fails to coerce (error -1700). TCP is the
        -- port forward's default protocol, so the property is just omitted.
        -- (Comments cannot appear inside a "¬"-continued record literal --
        -- AppleScript ends the logical line at the comment -- which is why
        -- this note sits above the record instead of next to the property.)
        set qemuConfig to {¬
            name:vmName, ¬
            architecture:"aarch64", ¬
            memory:vmMemory, ¬
            cpu cores:vmCPUCores, ¬
            hypervisor:true, ¬
            uefi:true, ¬
            drives:{¬
                {removable:true, interface:USB, source:isoWin11File}, ¬
                {removable:true, interface:USB, source:isoToolsFile}, ¬
                {interface:NVMe, guest size:vmDiskSize}¬
            }, ¬
            network interfaces:{¬
                {mode:emulated, port forwards:{¬
                    {host address:"127.0.0.1", host port:2222, guest port:22}¬
                }}¬
            }, ¬
            displays:{¬
                {hardware:"virtio-ramfb"}¬
            }¬
        }

        set newVM to make new virtual machine with properties {backend:qemu, configuration:qemuConfig}

        return "VM " & vmName & " created successfully"

    end tell
end run
