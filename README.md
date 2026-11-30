# EKKO

Ekko is a simple task runner. You can configure a number of tasks, group them up, and run them from the command line.

The syntax is similar to **Terraform** because it's both simple to implement as well as simple to read both at the code level as well as the user level.

## How It Works

I have used a number of solutions for maintaining my local configurations, dotfiles, installations, etc. What I have found is that either I split all the tools into specific things that I need to remember, or deal with complex solutions that end up trying to do too much.

**Ekko** tries to keep things simple. It just runs whatever you tell it from a given `.conf` file.

The format is simple:

```
# This is a group
group my_group {
    task my_task {
        # This are dependencies. They are run before the task is executed.
        needs other_task
        # This is what the actual task runs
        run "echo Hello"
    }
}

task other_task {
    run "echo World"
}
```

* A `group` is a way to keep tasks together. It helps organize the file, and provides a better way to manage dependencies.

* A `task` is what gets executed. The task (right now) can run anything. It is a shell command to be executed on the machine.

## The Future

As I slowly develop Ekko, I want to make it safer for myself, and tighten up the lexer.

Running raw commands is not great... The original purpose of this file was to replace the Brewfile runner. That works because Ruby's implementation for both homebrew and the brewfile allow for those commands to be run cleanly. I am building this lexer and language from the ground up and so using raw commands is the first iteration. But having specific syntax for `brew`, `mac`, `npm`, etc would be much better.

I'm not trying to implement every command available, but the runner ultimately should be safe to use. I'd never want something like `rm -rf ~/` to be executed by mistake just because it's possible.

Right now, we can only run tasks. But running a full group would be also a great. Having right dependencies via `needs` is great but can be cumbersome if the task has lots of dependencies. Using a group to run a  collection would help organize when a task has lots of dependencies, but allowing each of those to be setup as an individual task.

There are a lot of other ideas that can be interesting to explore as well:

* Should we have conditionals for a task such as OS type?
* Should `before` and `after` keywords be available? Technically this can be accomplished by organizing a task with its ordered needs, but it's not a clean flow. `before` and `after` add a world of complexity that may not be needed, but fun to explore.
* Should we have a clean task `needs` flow that allows to use a shorthand for internal tasks within a group?
* I want to have some way to allow string interpolation, flag passing etc to allow this commands to be slighly more dynamic. This would really help with making it a top tier tool rather than some static runner
