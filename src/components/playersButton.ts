import { controllerView, gameButtons } from "../api";
import { keyboardLayout, keyNames, nameOf } from "./padNames";

/// What player `number`, from 1, presses in a game for a place on the pad,
/// such as "East", as it is called on what they play with: what they chose
/// for that game, or else under Controllers. Without a controller yet it is
/// the button as an Xbox controller has it, the one most come with.
export async function playersButton(titleId: string, number: number, place: string): Promise<string> {
  const own = await gameButtons(titleId, number, null).catch(() => null);
  const at = own?.actions.flatMap((action) => action.at).find((each) => each.place === place);
  const player = at ? null : (await controllerView(titleId).catch(() => null))?.players[number - 1];
  const pad = at ? own!.pad : player?.pad;
  const inputs = (at ? at.inputs.join(" ") : player?.buttons[place]) || place;
  if (!pad || pad.handler === "None") return nameOf("xbox", place);
  return pad.family === "keyboard" ? (keyNames(inputs, await keyboardLayout())[0] ?? inputs) : nameOf(pad.family, inputs.split(" ")[0]);
}
