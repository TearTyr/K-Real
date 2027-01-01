"use strict"
const at = id => document.getElementById(id)

function show(answer) {
  at("title").textContent = answer.title
  at("trouble").hidden = true
  at("list").replaceChildren(...answer.pictures.map(picture => {
    const figure = document.createElement("figure")
    const image = new Image()
    image.src = "/saved/" + picture.name
    image.alt = picture.words
    const caption = document.createElement("figcaption")
    const remove = document.createElement("button")
    remove.textContent = "Remove"
    remove.onclick = () => ask({ what: "remove", name: picture.name })
    caption.append(picture.words, remove)
    figure.append(image, caption)
    return figure
  }))
}

function trouble(error) {
  at("trouble").textContent = error.message
  at("trouble").hidden = false
  console.error(error.message)
}

// Everything the program is asked for gives the list as it is then.
async function ask(question) {
  try {
    show(await kravo.ask(question))
  } catch (error) {
    trouble(error)
  }
}

// Large photos become at most 2000 points wide or high, and JPEG.
async function smaller(file) {
  const image = await createImageBitmap(file)
  const scale = Math.min(1, 2000 / Math.max(image.width, image.height))
  const canvas = new OffscreenCanvas(Math.round(image.width * scale), Math.round(image.height * scale))
  canvas.getContext("2d").drawImage(image, 0, 0, canvas.width, canvas.height)
  return canvas.convertToBlob({ type: "image/jpeg", quality: 0.9 })
}

async function keep(blob, words) {
  const name = Date.now() + ".jpg"
  await kravo.save(name, blob)
  await ask({ what: "add", name, words })
}

for (const id of ["camera", "file"]) {
  at(id).onchange = async event => {
    const file = event.target.files[0]
    event.target.value = ""
    if (!file) return
    try {
      await keep(await smaller(file), id === "camera" ? "Taken" : "Chosen")
    } catch (error) {
      trouble(error)
    }
  }
}

at("draw").onclick = async () => {
  const canvas = new OffscreenCanvas(600, 600)
  const pen = canvas.getContext("2d")
  pen.fillStyle = "#fffdf7"
  pen.fillRect(0, 0, 600, 600)
  for (let i = 0; i < 12; i++) {
    pen.fillStyle = `hsl(${Math.random() * 360} 70% 55%)`
    pen.beginPath()
    pen.arc(Math.random() * 600, Math.random() * 600, 20 + Math.random() * 90, 0, 7)
    pen.fill()
  }
  try {
    await keep(await canvas.convertToBlob({ type: "image/jpeg" }), "Drawn")
  } catch (error) {
    trouble(error)
  }
}

// --- the reminder ---

const SAYS = { title: "Time to draw", words: "Ten minutes are enough." }

function reminded() {
  const mine = kravo.reminders().daily
  at("reminded").textContent = !mine ? "No reminder is set."
    : `Reminder each day at ${String(mine.hour).padStart(2, "0")}:${String(mine.minute).padStart(2, "0")}`
}

at("reminder").onsubmit = event => {
  event.preventDefault()
  const [hour, minute] = at("time").value.split(":").map(Number)
  kravo.remind("daily", { ...SAYS, hour, minute })
  reminded()
}

at("soon").onclick = () => kravo.remind("soon", { ...SAYS, at: Date.now() + 5000 })

at("never").onclick = () => {
  kravo.forget("daily")
  reminded()
}

function opened() {
  if (kravo.opened_by()) console.log("opened by the reminder " + kravo.opened_by())
}

addEventListener("reminder", opened)
opened()
reminded()
ask({ what: "list" })
