package org.bukkit.command;

public final class PluginCommand {
    private final Command command;
    private CommandExecutor executor;

    public PluginCommand(String name) {
        this.command = new Command(name);
    }

    public Command getCommand() {
        return command;
    }

    public String getName() {
        return command.getName();
    }

    public void setExecutor(CommandExecutor executor) {
        this.executor = executor;
    }

    public CommandExecutor getExecutor() {
        return executor;
    }
}
