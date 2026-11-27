# Sending rides to Strava

A Rustine server can send its players' rides to Strava as they end. It
takes an application of the server's own at Strava: Strava's API agreement
does not let applications share their keys, so the game ships none, and
each server that wants this registers one.

What follows is for whoever runs a server. Players only see a button.

## Registering the application

1. With the Strava account that will own the application, open
   <https://www.strava.com/settings/api> and create an application. Strava
   decides who may create one and how many athletes a new application may
   link before it reviews it: its
   [developer pages](https://developers.strava.com/docs/getting-started/)
   say what holds today.
2. Fill in:
   - **Website**: where your server is, e.g. `https://rustine.example.org`;
   - **Authorization Callback Domain**: the host of that address and
     nothing else, e.g. `rustine.example.org`. Strava only sends players
     back to addresses of this domain: it has to be the host of
     `--public-url`;
   - **the application's icon**: Strava shows it to players beside the
     name, where they allow the link and in the list of what they have
     linked. Rustine sends none: the picture is the one uploaded on this
     page, and `assets/icon/rustine-512.png` is the game's.
3. Note the **Client ID** and the **Client Secret**.

## Telling the server

```sh
RUSTINE_PUBLIC_URL=https://rustine.example.org
RUSTINE_STRAVA_CLIENT_ID=12345
RUSTINE_STRAVA_CLIENT_SECRET=…
```

Both are needed, with `--public-url`; the server refuses to start with
half of them. Keep the secret out of any repository and of the command
line (other users of the machine can read a command line): an environment
file read by Docker Compose, with its permissions set for you alone, is the
place for it.

Once restarted, the log says `players can link their Strava account`, and
`/api/v1/server` answers `"strava": true`: games show the button.

Strava lets an application link only so many athletes (its "athlete
capacity", on the application's page: one for a new one, more once Strava
raised it). Tell the server how many:

```sh
RUSTINE_STRAVA_ATHLETES=10
```

Once that many accounts are linked, a player who starts a link is told the
application is full (`strava_full`) rather than sent to Strava for nothing;
an account linked already may link again. The administrators' page shows,
above the accounts, how many are linked of how many, marks each linked
account "Strava", and takes a link back ("Revoke Strava": its tokens given
back to Strava, as when its owner unlinks, and noted in the account's
journal), which frees its place.

## What players do

In the game, **Settings**, then **Connect with Strava**; or on the
website, **My account**, **Connected services**, which also says whose
account at Strava is linked and since when, and takes the link back.
Their browser opens at Strava, which asks whether your application may
*upload their activities*, then on a page of your server, `/strava`,
which names the Rustine account about to be linked and waits for a
click. That click is there on purpose: what Strava sends back does not
say who started the linking, so the page shows whose account it is
before anything is linked. The website opens the address the server
gives only when it is Strava's own, as the game does.

From then on:

- a ride on a trainer goes to Strava when it ends, as a virtual ride (not
  flagged as on a trainer, which would leave its map out of the feed);
  the player can turn that off;
- a ride on the keyboard, or one made up by the game, only goes when its
  rider asks, from the ride's screen;
- the ride's screen says where it stands and links to its page at Strava;
- **Track**, in the same settings, says whether what leaves (to Strava,
  and in the `.fit` file to save) tells where the ride went. A route made
  from a loop around someone's home tells where they live;
- **Unlink Strava** takes the link back, here and at Strava.

Deleting a ride in Rustine does not delete it at Strava: the server asks
for no right to do that.

## What the server keeps, and what it sends

- For each linked account: the two tokens Strava gives (an access token
  good for six hours and the refresh token that renews it), and the
  member's number and name at Strava. The server has to use the tokens,
  even with the game closed: they are sealed (XChaCha20-Poly1305) with a
  key of the server's own (`data/keys/secrets.key`, out of the database
  and its daily copies), not with the player's vault; tokens kept before
  0.58 are sealed when the server starts. They are never in an answer of
  the API nor in the log. Whoever holds the database and that key can
  read them: keep the key apart from the copies.
- A ride kept sealed in its rider's vault (`docs/security.md`) goes to
  Strava from a copy kept as it came, until Strava has it.
- The link only lets the server add activities (`activity:write`). It
  asks for nothing else and reads nothing at Strava.
- To Strava goes the ride's FIT file, its title, and the game's own
  identifier for it, which keeps a ride sent twice from showing twice;
  and, under the title, a line in the rider's language saying the ride
  was ridden with Rustine, with the address of the server's site
  (`RUSTINE_PUBLIC_URL`; no line where it is not set).
- Unlinking, deleting the account, or an administrator deleting it, gives
  the tokens back to Strava (`/oauth/revoke`) and erases them here.

The privacy page of the website says the same to players.

## When it does not work

- **"Strava would not link this account"** on the `/strava` page: the
  Client Secret is wrong, or the code Strava gave was already used (the
  page was reloaded): start again from the game. The server's log has
  Strava's own words.
- Strava shows an error instead of its question: the Authorization
  Callback Domain is not the host of `--public-url`.
- **The link is said broken** in the game: the player took the
  application's access back at Strava (Settings, My Apps). Linking again
  repairs it.
- A ride stays "on its way": Strava did not answer, or asked to slow
  down. The server tries again, further and further apart, a dozen times,
  then says the ride was not sent; its rider can send it again.
- Strava limits how many calls an application makes per quarter of an
  hour and per day. A ride costs two or three.

## The rules that come with an application

The application is yours: Strava's API agreement and its brand guidelines
bind whoever registered it. The game names Strava in text and in Strava's
orange; it ships none of Strava's artwork.
