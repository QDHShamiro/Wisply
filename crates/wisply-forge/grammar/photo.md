# Photo (`photo "img.jpg" az=0 el=10`, one line per photo)
Projects a real photo onto the model: the object is cut out of the background, the camera (az = angle
around Y, 0 = looking at the +Z front; el = height angle) is fitted to the silhouette, seen faces get the
photo as texture, hidden faces get its mean colour. `crop=x0,y0,x1,y1` (0..1), `nofit`, `noback`, `notint`,
`nowarp` (no outline warp), `norefit` (lathe radii are not fitted to the photo outline).
`--fit sheet.png` shows photo | model | overlap; `--quality game|photo` (game: <=15k tris, people get
Idle/Walk/Run clips, `--lod 3` and `--bake 1024` on, `--bake 0` = off; photo: 2x detail, 2K texture).
