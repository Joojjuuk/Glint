-- Runs a .luau exported by Glint outside Roblox, with a minimal fake environment.
-- Usage: lune run tests/luau/mock.luau <path to the .luau>
-- Output: one line per fact, `key=value`.

local process = require("@lune/process")
local fs = require("@lune/fs")
local luau = require("@lune/luau")
local task = require("@lune/task")

local path = process.args[1]
assert(path, "missing the .luau path")

local emits = {}
local instances = {}
local destroyed = 0

local MetaInst = {}
MetaInst.__index = MetaInst

function MetaInst:Emit(n)
	local name = self.Name or self.ClassName
	emits[name] = (emits[name] or 0) + n
end

function MetaInst:Destroy()
	if self._destroyed then return end
	self._destroyed = true
	destroyed += 1
	-- Keeps where an Attachment was in the world (its Parent is gone after this): the probe reads it at the end.
	if self.ClassName == "Attachment" and self.Parent and self.Parent.CFrame then
		self.World = self.Parent.CFrame * self.Position
	end
	for _, child in ipairs(instances) do
		if child.Parent == self then child:Destroy() end
	end
	self.Parent = nil
end

function MetaInst:FindFirstChild(name)
	for _, child in ipairs(instances) do
		if child.Parent == self and child.Name == name and not child._destroyed then return child end
	end
	return nil
end

-- No waiting in the mock: a child that is not there yet is not coming.
function MetaInst:WaitForChild(name)
	return self:FindFirstChild(name)
end

function MetaInst:FindFirstChildWhichIsA(class, recursive)
	for _, child in ipairs(instances) do
		if child.Parent == self and not child._destroyed then
			if child.ClassName == class then return child end
			local found = recursive and child:FindFirstChildWhichIsA(class, true)
			if found then return found end
		end
	end
	return nil
end

-- Copies the fields (not the Parent): a clone starts with no parent, as in Roblox.
function MetaInst:Clone()
	local copy = setmetatable({}, MetaInst)
	for k, v in pairs(self) do
		if k ~= "Parent" and k ~= "_destroyed" then copy[k] = v end
	end
	table.insert(instances, copy)
	return copy
end

-- Vector3 as in Roblox: X, Y, Z for the math, and kind/args for the output (`show`).
local function Vector3(x, y, z)
	return { X = x, Y = y, Z = z, kind = "Vector3", args = { x, y, z } }
end

-- Rotations as 3x3 matrices, R[row][col]. Roblox's order for angles is YXZ: Ry * Rx * Rz.
local function matmul(a, b)
	local m = {}
	for i = 1, 3 do
		m[i] = {}
		for j = 1, 3 do
			m[i][j] = a[i][1] * b[1][j] + a[i][2] * b[2][j] + a[i][3] * b[3][j]
		end
	end
	return m
end

local function rotate(R, x, y, z)
	return R[1][1] * x + R[1][2] * y + R[1][3] * z,
		R[2][1] * x + R[2][2] * y + R[2][3] * z,
		R[3][1] * x + R[3][2] * y + R[3][3] * z
end

local IDENTITY = { { 1, 0, 0 }, { 0, 1, 0 }, { 0, 0, 1 } }

local function fromOrientation(rx, ry, rz)
	local cx, sx, cy, sy, cz, sz = math.cos(rx), math.sin(rx), math.cos(ry), math.sin(ry), math.cos(rz), math.sin(rz)
	local Rx = { { 1, 0, 0 }, { 0, cx, -sx }, { 0, sx, cx } }
	local Ry = { { cy, 0, sy }, { 0, 1, 0 }, { -sy, 0, cy } }
	local Rz = { { cz, -sz, 0 }, { sz, cz, 0 }, { 0, 0, 1 } }
	return matmul(Ry, matmul(Rx, Rz))
end

-- Fake CFrame: position and rotation, enough for anchors, pivots and attachments.
local CFrame = {}
local MetaCFrame = {}
MetaCFrame.__index = MetaCFrame
MetaCFrame.__mul = function(a, b)
	local dx, dy, dz = rotate(a.R, b.X, b.Y, b.Z)
	if getmetatable(b) == MetaCFrame then
		return setmetatable({ X = a.X + dx, Y = a.Y + dy, Z = a.Z + dz, R = matmul(a.R, b.R) }, MetaCFrame)
	end
	return Vector3(a.X + dx, a.Y + dy, a.Z + dz)
end
function CFrame.new(x, y, z)
	return setmetatable({ X = x or 0, Y = y or 0, Z = z or 0, R = IDENTITY }, MetaCFrame)
end
function CFrame.fromOrientation(rx, ry, rz)
	return setmetatable({ X = 0, Y = 0, Z = 0, R = fromOrientation(rx, ry, rz) }, MetaCFrame)
end

-- Rounds the output: cos(90 degrees) is not exactly 0 in floats.
local function round(x)
	local r = math.floor(x * 1000 + 0.5) / 1000
	if r == 0 then return 0 end
	return r
end

-- Roblox's LookVector: the -Z axis of the CFrame.
local function look(inst)
	if not inst.CFrame then return nil end
	local x, y, z = rotate(inst.CFrame.R, 0, 0, -1)
	return Vector3(round(x), round(y), round(z))
end

local Instance = {}
function Instance.new(class)
	local inst = setmetatable({ ClassName = class }, MetaInst)
	-- Changed:Connect keeps the handlers; the mock's tween calls them after it sets Value.
	if class == "Vector3Value" then
		inst.Changed = { handlers = {}, Connect = function(self, f) table.insert(self.handlers, f) end }
	end
	table.insert(instances, inst)
	return inst
end

-- Character anchor or CurrentCamera: it exists before the effect, so it is not added to `instances`.
local function anchor(name)
	return setmetatable({ Name = name, CFrame = CFrame.new() }, MetaInst)
end

local workspace = anchor("Workspace")
workspace.CurrentCamera = anchor("CurrentCamera")
local replicated = anchor("ReplicatedStorage")

-- Ids passed to LoadAsset, in order. Each one comes back as a Model with one MeshPart inside,
-- except 404: an empty Model, as an asset without a MeshPart.
local loaded = {}
local InsertService = {}
function InsertService:LoadAsset(id)
	table.insert(loaded, tostring(id))
	local model = Instance.new("Model")
	if tostring(id) ~= "404" then Instance.new("MeshPart").Parent = model end
	return model
end

-- RunService: the client by default; `lune run mock.luau <file> <yaw> server` runs as the server.
-- RenderStepped keeps each connection; the frame loop below fires the ones still connected.
local isClient = process.args[3] ~= "server"
local renderConns = {}
local RenderStepped = { connects = 0 }
function RenderStepped:Connect(f)
	self.connects += 1
	local conn = { handler = f, connected = true }
	function conn:Disconnect() self.connected = false end
	table.insert(renderConns, conn)
	return conn
end
local RunService = { RenderStepped = RenderStepped }
function RunService:IsClient() return isClient end

local tweens = 0
local TweenService = {}
function TweenService:Create(obj, _info, props)
	return {
		Play = function(_self)
			for k, v in pairs(props) do obj[k] = v end
			-- The final value only (no interpolation here); a Vector3Value's Changed then runs its handlers.
			if obj.Changed then
				for _, f in ipairs(obj.Changed.handlers) do f() end
			end
			tweens += 1
		end,
	}
end

local function constructor(name)
	return {
		new = function(...)
			return { kind = name, args = { ... } }
		end,
	}
end

local Enum = setmetatable({}, {
	__index = function(_, kind)
		return setmetatable({}, {
			__index = function(_, value) return kind .. "." .. value end,
		})
	end,
})

local env = setmetatable({
	game = {
		GetService = function(_, name)
			local services = { TweenService = TweenService, InsertService = InsertService, ReplicatedStorage = replicated, RunService = RunService }
			return services[name]
		end,
	},
	workspace = workspace,
	Instance = Instance,
	CFrame = CFrame,
	Vector3 = { new = Vector3 },
	Vector2 = constructor("Vector2"),
	Color3 = { fromRGB = function(...) return { kind = "Color3", args = { ... } } end },
	NumberRange = constructor("NumberRange"),
	NumberSequence = constructor("NumberSequence"),
	NumberSequenceKeypoint = constructor("NumberSequenceKeypoint"),
	ColorSequence = constructor("ColorSequence"),
	ColorSequenceKeypoint = constructor("ColorSequenceKeypoint"),
	TweenInfo = constructor("TweenInfo"),
	Enum = Enum,
	task = task,
}, { __index = _G })

-- Optional second argument: the yaw of the `root` anchor in degrees (0 by default).
local root = anchor("root")
root.CFrame = CFrame.fromOrientation(0, math.rad(tonumber(process.args[2]) or 0), 0)

local shakenFrames = 0
local ok, err = pcall(function()
	local source = fs.readFile(path)
	local M = luau.load(source, { environment = env })()
	-- The mock is the server: a module with meshes loads them first, as GlintMeshLoader does.
	if M.preload then M.preload() end
	M.play({
		root = root,
		hand = anchor("hand"),
		["weapon.base"] = anchor("weapon.base"),
		["weapon.tip"] = anchor("weapon.tip"),
		target = anchor("target"),
		marks = { 0, 0.3 },
	})
	-- Frames of 2.5 / 150 s. A frame counts when a handler moved the camera (the shake).
	local cam = workspace.CurrentCamera
	for _ = 1, 150 do
		task.wait(2.5 / 150)
		local before = cam.CFrame
		for _, conn in ipairs(renderConns) do
			if conn.connected then conn.handler(2.5 / 150) end
		end
		if cam.CFrame ~= before then shakenFrames += 1 end
	end
end)

local alive = 0
for _, inst in ipairs(instances) do
	if not inst._destroyed then alive += 1 end
end

local names = {}
for name in pairs(emits) do table.insert(names, name) end
table.sort(names)
for _, name in ipairs(names) do
	print(string.format("emit.%s=%d", name, emits[name]))
end

-- Ids that preload asked for, and the templates it left in GlintMeshes.
local function show(v)
	if type(v) ~= "table" then return tostring(v) end
	local parts = {}
	for _, a in ipairs(v.args or {}) do table.insert(parts, tostring(a)) end
	return (v.kind or "?") .. "(" .. table.concat(parts, ",") .. ")"
end
local folder = replicated:FindFirstChild("GlintMeshes")
local templates = {}
for _, inst in ipairs(instances) do
	if folder and inst.Parent == folder then table.insert(templates, inst.Name .. ":" .. inst.ClassName) end
end
print("loaded=" .. table.concat(loaded, ","))
print("glintmeshes=" .. table.concat(templates, ","))

-- The test effects' probes: `w` (MeshPart, printed as mesh.w) and `p` (Part, printed as part.p). Their props after
-- play, and whether each was destroyed. Only the objects that exist show up.
local probes = { w = "mesh.w", p = "part.p" }
for _, inst in ipairs(instances) do
	local label = probes[inst.Name]
	if label and (inst.ClassName == "MeshPart" or inst.ClassName == "Part") then
		for _, prop in ipairs({ "Size", "Material", "Color", "Anchored", "CanCollide", "CanQuery", "Transparency" }) do
			print(string.format("%s.%s=%s", label, prop, show(inst[prop])))
		end
		print(string.format("%s.LookVector=%s", label, show(look(inst))))
		print(string.format("%s.destroyed=%s", label, tostring(inst._destroyed == true)))
	end
	-- The attachment `a`: its world position, kept when it was destroyed by the cleanup.
	if inst.Name == "a" and inst.ClassName == "Attachment" then
		local world = inst.World and Vector3(round(inst.World.X), round(inst.World.Y), round(inst.World.Z))
		print("attachment.a.world=" .. show(world))
	end
end

print(string.format("tweens=%d", tweens))
local stillConnected = 0
for _, conn in ipairs(renderConns) do
	if conn.connected then stillConnected += 1 end
end
print(string.format("shake.connects=%d", RenderStepped.connects))
print(string.format("shake.frames=%d", shakenFrames))
print(string.format("shake.connected=%d", stillConnected))
print(string.format("created=%d", #instances))
print(string.format("destroyed=%d", destroyed))
print(string.format("alive=%d", alive))
print("error=" .. (ok and "none" or tostring(err)))
