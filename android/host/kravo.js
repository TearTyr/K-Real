// The side of the page. A page loads it with <script src="/kravo.js"></script>.
//
//   answer = await kravo.ask(question)       the app's program gets the question and answers
//   await kravo.save(name, blob)             a picture or file becomes "/saved/" + name
//   await kravo.share(name, blob)            the user picks an app that gets this file
//   await kravo.save_as(name, type, write)   the user chooses where a new file goes, and write(add) fills it
//   await kravo.remind(id, {title, words, hour, minute})
"use strict"

const kravo = (() => {
  const waiting = new Map()
  let placing = null
  let last = Date.now()

  function pick(id) {
    const one = waiting.get(id)
    waiting.delete(id)
    return one
  }

  function check(trouble) {
    if (trouble) throw new Error(trouble)
  }

  async function base64(blob) {
    const bytes = new Uint8Array(await blob.arrayBuffer())
    let text = ""
    for (let i = 0; i < bytes.length; i += 8192) {
      text += String.fromCharCode(...bytes.subarray(i, i + 8192))
    }
    return btoa(text)
  }

  return {
    // Any value that JSON can hold goes to the program, and one comes back.
    ask(question) {
      return new Promise((done, failed) => {
        const id = String(++last)
        waiting.set(id, { done, failed })
        kravoHost.ask(id, JSON.stringify(question))
      })
    },

    // Keeps a Blob or File. A file of this name is replaced when the new one is complete.
    async save(name, blob) {
      if (!/^[\w-][\w.-]*$/.test(name)) throw new Error(`"${name}" cannot be the name of a file`)
      const size = 768 * 1024
      for (let at = 0; at === 0 || at < blob.size; at += size) {
        check(kravoHost.add_piece(name, await base64(blob.slice(at, at + size)), at === 0))
      }
      check(kravoHost.keep(name))
      return "/saved/" + name
    },

    // Gives a Blob as a file to another app that the user picks.
    async share(name, blob) {
      await this.save(name, blob)
      check(kravoHost.share(name, blob.type || "application/octet-stream"))
    },

    // The user chooses where a new file goes, such as the phone's downloads. `write` gets a
    // function that adds a Blob, and no more than one piece is in memory at a time. Gives false
    // when no place was chosen. When `write` fails, the file goes again.
    async save_as(name, type, write) {
      if (placing) placing(null)
      const said = await new Promise(done => {
        placing = done
        kravoHost.place(name, type)
      })
      if (said === null) return false
      check(said)
      const size = 768 * 1024
      let whole = false, trouble = ""
      try {
        await write(async blob => {
          for (let at = 0; at < blob.size; at += size) check(kravoHost.put(await base64(blob.slice(at, at + size))))
        })
        whole = true
      } finally {
        trouble = kravoHost.put_away(whole)
      }
      check(trouble)
      return true
    },

    // A notification each day at hour:minute. More is possible:
    //   days: "0111110"    only on these days, from Sunday on
    //   from: time         not before this time (milliseconds, as Date.now())
    //   at: time           once, at this time, in place of hour and minute
    // The same id replaces an older reminder.
    remind(id, reminder) {
      check(kravoHost.remind(id, JSON.stringify(reminder)))
    },

    forget(id) {
      kravoHost.forget(id)
    },

    reminders() {
      const all = JSON.parse(kravoHost.reminders())
      for (const id in all) all[id] = JSON.parse(all[id])
      return all
    },

    // May the app show notifications? The user is asked with the first reminder.
    may_notify() {
      return kravoHost.may_notify()
    },

    // The id of the reminder that opened the app, or "". When one is tapped while the app
    // runs, the page gets the event "reminder" on window.
    opened_by() {
      return kravoHost.opened_by()
    },

    // --- called by the app ---

    placed(said) {
      const done = placing
      placing = null
      if (done) done(said)
    },

    was_opened() {
      window.dispatchEvent(new Event("reminder"))
    },

    // "ID {json}", where the JSON holds `value` or `error`
    answer(line) {
      const space = line.indexOf(" ")
      const one = pick(line.slice(0, space))
      if (!one) return
      const said = JSON.parse(line.slice(space + 1))
      if ("error" in said) one.failed(new Error(said.error))
      else one.done(said.value)
    },

    ended(reason) {
      for (const id of [...waiting.keys()]) pick(id).failed(new Error(reason))
    },
  }
})()
